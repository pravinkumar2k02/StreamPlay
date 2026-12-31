//! Turns an HTTP(S) download endpoint into a seekable byte source without saving the video.
//!
//! Copes with endpoints that answer with `Content-Disposition: attachment` and
//! `application/octet-stream`, reject HEAD, redirect, need cookies or headers, or ignore Range.
//! The temporary buffer files live in one cache folder and are deleted on [`Session::close`].

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{self, HeaderValue};
use reqwest::{StatusCode, Url};

use crate::block_cache::{self, BlockCache};
use crate::request::StreamRequest;
use crate::ring_cache::{self, RingCache};
use crate::sniffer::{self, ContainerFormat};

const PROBE_BYTES: usize = 64 * 1024;
const SMALL_SKIP_DRAIN_BYTES: u64 = 256 * 1024;
const MAX_RANGE_RETRIES: u32 = 4;
const MAX_PUMP_RECONNECTS: u32 = 4;
const CHUNK_BYTES: usize = 64 * 1024;
/// In sequential mode, how far past the newest byte a seek may still wait for the download.
const SEQUENTIAL_WAIT_AHEAD_BYTES: u64 = 16 * 1024 * 1024;
const NETWORK_TIMEOUT: Duration = Duration::from_secs(30);

pub const CACHE_FILE_PREFIXES: [&str; 2] = ["stream_range_", "stream_seq_"];

#[derive(Debug, Clone)]
pub struct OpenError {
    pub message: String,
    pub status: Option<u16>,
    pub is_html: bool,
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for OpenError {}

/// What the endpoint turned out to be.
#[derive(Debug, Clone)]
pub struct Meta {
    pub supports_range: bool,
    pub total_length: Option<u64>,
    pub format: ContainerFormat,
    pub resolved_url: String,
    pub display_title: String,
}

#[derive(Debug, Clone, Default)]
pub struct StreamStats {
    pub display_title: String,
    pub format: ContainerFormat,
    pub supports_range: bool,
    pub total_bytes: Option<u64>,
    pub buffered_bytes: u64,
    pub stream_cursor_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub buffering_complete: bool,
    pub resolved_url: String,
    pub error_message: Option<String>,
}

pub struct SessionConfig {
    pub cache_dir: PathBuf,
    pub max_range_cache_bytes: u64,
    pub ring_capacity_bytes: u64,
}

impl SessionConfig {
    pub fn new(cache_dir: impl Into<PathBuf>) -> Self {
        Self {
            cache_dir: cache_dir.into(),
            max_range_cache_bytes: block_cache::DEFAULT_MAX_CACHE_BYTES,
            ring_capacity_bytes: ring_cache::DEFAULT_RING_CAPACITY_BYTES,
        }
    }
}

/// Cookies set during redirects, plus the one the user typed, which goes to the origin host only.
struct SessionCookies {
    jar: Jar,
    typed: Option<String>,
    origin_host: Option<String>,
}

impl CookieStore for SessionCookies {
    fn set_cookies(&self, cookie_headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        self.jar.set_cookies(cookie_headers, url);
    }

    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        let from_jar = self.jar.cookies(url);
        let typed = self.typed.as_deref().filter(|_| same_host(self.origin_host.as_deref(), url));
        let Some(typed) = typed else { return from_jar };
        let jar_text = from_jar.as_ref().and_then(|v| v.to_str().ok()).unwrap_or("");
        let name = |pair: &str| pair.split('=').next().unwrap_or("").trim().to_owned();
        let jar_names: Vec<String> = jar_text.split(';').map(name).collect();
        let merged = typed
            .split(';')
            .map(str::trim)
            .filter(|pair| !pair.is_empty() && !jar_names.contains(&name(pair)))
            .chain(jar_text.split(';').map(str::trim).filter(|pair| !pair.is_empty()))
            .collect::<Vec<_>>()
            .join("; ");
        HeaderValue::from_str(&merged).ok()
    }
}

fn same_host(origin: Option<&str>, url: &Url) -> bool {
    match (origin, url.host_str()) {
        (Some(origin), Some(target)) => origin.eq_ignore_ascii_case(target),
        _ => true,
    }
}

pub fn build_client(request: &StreamRequest) -> Result<Client, reqwest::Error> {
    let cookies = SessionCookies {
        jar: Jar::default(),
        typed: request.cookie.clone().filter(|c| !c.trim().is_empty()),
        origin_host: request.origin_host(),
    };
    let mut builder = Client::builder()
        .cookie_provider(Arc::new(cookies))
        .redirect(reqwest::redirect::Policy::limited(20))
        // The automatic Referer on redirects would replace the one the user gave.
        .referer(false)
        .connect_timeout(Duration::from_secs(20))
        // For the blocking client this bounds the wait for headers and then each body read.
        .timeout(NETWORK_TIMEOUT);
    if request.allow_insecure_tls {
        builder = builder.tls_danger_accept_invalid_certs(true).tls_danger_accept_invalid_hostnames(true);
    }
    builder.build()
}

fn origin_request(client: &Client, request: &StreamRequest, url: &str) -> RequestBuilder {
    let mut builder = client.get(url);
    let origin = request.origin_host();
    let same = Url::parse(url).map_or(true, |u| same_host(origin.as_deref(), &u));
    for (name, value) in request.origin_headers() {
        // The typed cookie comes from the cookie store; Authorization never goes to another host.
        if name.eq_ignore_ascii_case("cookie") || (name.eq_ignore_ascii_case("authorization") && !same) {
            continue;
        }
        builder = builder.header(name, value);
    }
    builder
}

fn describe(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        let cause_text = cause.to_string();
        if !text.contains(&cause_text) {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }
    text
}

fn read_at_most(reader: &mut impl Read, max: usize) -> io::Result<Vec<u8>> {
    let mut out = vec![0; max];
    let mut total = 0;
    while total < max {
        match reader.read(&mut out[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    out.truncate(total);
    Ok(out)
}

struct ContentRange {
    end: Option<u64>,
    total: Option<u64>,
}

/// `bytes 0-65535/1234` or `bytes 0-65535/*`.
fn parse_content_range(header: Option<&str>) -> ContentRange {
    let parsed = header.and_then(|h| {
        let (unit, spec) = h.trim().split_at_checked(5)?;
        let (range, total) = unit.eq_ignore_ascii_case("bytes").then_some(spec)?.trim().split_once('/')?;
        let (_, end) = range.split_once('-')?;
        Some(ContentRange { end: end.trim().parse().ok(), total: total.trim().parse().ok() })
    });
    parsed.unwrap_or(ContentRange { end: None, total: None })
}

// ---- A cancellable connection ----

enum Chunk {
    Status(StatusCode),
    Data(Vec<u8>),
    Failed(String),
}

/// A response body read on its own thread, so a waiting reader can give up at once.
struct Connection {
    chunks: Receiver<Chunk>,
    pending: Vec<u8>,
    taken: usize,
    /// File offset of the next byte.
    position: u64,
}

impl Connection {
    fn request(request: RequestBuilder, position: u64) -> Self {
        let (sender, chunks) = sync_channel(4);
        std::thread::spawn(move || match request.send() {
            Ok(response) => {
                if sender.send(Chunk::Status(response.status())).is_ok() {
                    forward(response, &sender);
                }
            }
            Err(e) => {
                let _ = sender.send(Chunk::Failed(describe(&e)));
            }
        });
        Self { chunks, pending: Vec::new(), taken: 0, position }
    }

    fn resume(response: Response, position: u64) -> Self {
        let (sender, chunks) = sync_channel(4);
        std::thread::spawn(move || forward(response, &sender));
        Self { chunks, pending: Vec::new(), taken: 0, position }
    }

    fn next_chunk(&mut self, cancel: &dyn Fn() -> bool) -> io::Result<Option<Chunk>> {
        loop {
            if cancel() {
                return Err(io::Error::other("Stream read cancelled"));
            }
            match self.chunks.recv_timeout(Duration::from_millis(50)) {
                Ok(chunk) => return Ok(Some(chunk)),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
            }
        }
    }

    fn status(&mut self, cancel: &dyn Fn() -> bool) -> io::Result<StatusCode> {
        match self.next_chunk(cancel)? {
            Some(Chunk::Status(status)) => Ok(status),
            Some(Chunk::Failed(message)) => Err(io::Error::other(message)),
            _ => Err(io::Error::other("Connection closed before a response")),
        }
    }

    /// `Ok(0)` is the end of the body.
    fn read(&mut self, dest: &mut [u8], cancel: &dyn Fn() -> bool) -> io::Result<usize> {
        while self.taken == self.pending.len() {
            match self.next_chunk(cancel)? {
                Some(Chunk::Data(data)) => {
                    self.pending = data;
                    self.taken = 0;
                }
                Some(Chunk::Failed(message)) => return Err(io::Error::other(message)),
                Some(Chunk::Status(_)) => {}
                None => return Ok(0),
            }
        }
        let n = dest.len().min(self.pending.len() - self.taken);
        dest[..n].copy_from_slice(&self.pending[self.taken..self.taken + n]);
        self.taken += n;
        self.position += n as u64;
        Ok(n)
    }
}

fn forward(mut response: Response, sender: &std::sync::mpsc::SyncSender<Chunk>) {
    let mut buffer = vec![0; CHUNK_BYTES];
    loop {
        let chunk = match response.read(&mut buffer) {
            Ok(0) => return,
            Ok(n) => Chunk::Data(buffer[..n].to_vec()),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => Chunk::Failed(describe(&e)),
        };
        let failed = matches!(chunk, Chunk::Failed(_));
        if sender.send(chunk).is_err() || failed {
            return;
        }
    }
}

// ---- Shared counters ----

struct SpeedWindow {
    start: Instant,
    bytes: u64,
    last: Instant,
}

struct Telemetry {
    stats: Mutex<StreamStats>,
    speed: Mutex<SpeedWindow>,
}

impl Telemetry {
    fn record(&self, bytes: u64) {
        let mut window = self.speed.lock().unwrap();
        let now = Instant::now();
        window.last = now;
        window.bytes += bytes;
        let elapsed = now.duration_since(window.start).as_millis() as u64;
        if elapsed >= 700 {
            self.stats.lock().unwrap().speed_bytes_per_sec = window.bytes * 1000 / elapsed;
            window.start = now;
            window.bytes = 0;
        }
    }

    fn set_error(&self, message: impl Into<String>) {
        self.stats.lock().unwrap().error_message = Some(message.into());
    }

    fn publish_ring(&self, ring: &RingCache) {
        let (used, written, eof) = (ring.disk_bytes_used(), ring.bytes_written(), ring.is_eof());
        let mut stats = self.stats.lock().unwrap();
        stats.buffered_bytes = used;
        stats.stream_cursor_bytes = written;
        stats.buffering_complete = eof;
    }
}

// ---- The session ----

#[derive(Default)]
struct RangeState {
    connection: Option<Connection>,
    assembler: Vec<u8>,
    staging_block: Option<u64>,
    staging_filled: usize,
}

impl RangeState {
    fn drop_connection(&mut self) {
        self.connection = None;
        self.staging_block = None;
        self.staging_filled = 0;
    }

    /// Collects downloaded bytes into whole blocks and hands each full one to the cache.
    fn feed(&mut self, start: u64, mut data: &[u8], total: Option<u64>, cache: &BlockCache) {
        let size = cache.block_size();
        self.assembler.resize(size, 0);
        let mut position = start;
        while !data.is_empty() {
            let block = position / size as u64;
            let within = (position % size as u64) as usize;
            if self.staging_block != Some(block) {
                if within != 0 {
                    // Started inside a block: its head is missing, so it cannot be cached.
                    let skip = data.len().min(size - within);
                    position += skip as u64;
                    data = &data[skip..];
                    continue;
                }
                self.staging_block = Some(block);
                self.staging_filled = 0;
            }
            if within != self.staging_filled {
                self.staging_block = None;
                self.staging_filled = 0;
                continue;
            }
            let n = data.len().min(size - self.staging_filled);
            self.assembler[self.staging_filled..self.staging_filled + n].copy_from_slice(&data[..n]);
            self.staging_filled += n;
            position += n as u64;
            data = &data[n..];

            let last_of_file = total.is_some_and(|t| block * size as u64 + self.staging_filled as u64 >= t);
            if self.staging_filled == size || last_of_file {
                cache.write_block(block, &self.assembler[..self.staging_filled]);
                self.staging_block = None;
                self.staging_filled = 0;
            }
        }
    }
}

pub struct Session {
    pub request: StreamRequest,
    config: SessionConfig,
    id: String,
    client: OnceLock<Client>,
    meta: OnceLock<Meta>,
    probe: Mutex<()>,
    range: Mutex<RangeState>,
    blocks: OnceLock<BlockCache>,
    ring: OnceLock<Arc<RingCache>>,
    /// Where the player last read in sequential mode; the download waits rather than overrun it.
    reader_position: Arc<AtomicU64>,
    telemetry: Arc<Telemetry>,
    closed: Arc<AtomicBool>,
}

impl Session {
    pub fn new(request: StreamRequest, config: SessionConfig) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = format!("{}_{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed));
        let stats = StreamStats {
            display_title: request.title.clone().unwrap_or_else(|| "Connecting...".into()),
            resolved_url: request.url.clone(),
            ..StreamStats::default()
        };
        let now = Instant::now();
        Self {
            request,
            config,
            id,
            client: OnceLock::new(),
            meta: OnceLock::new(),
            probe: Mutex::new(()),
            range: Mutex::default(),
            blocks: OnceLock::new(),
            ring: OnceLock::new(),
            reader_position: Arc::default(),
            telemetry: Arc::new(Telemetry {
                stats: Mutex::new(stats),
                speed: Mutex::new(SpeedWindow { start: now, bytes: 0, last: now }),
            }),
            closed: Arc::default(),
        }
    }

    pub fn meta(&self) -> Option<&Meta> {
        self.meta.get()
    }

    pub fn stats(&self) -> StreamStats {
        let idle = self.telemetry.speed.lock().unwrap().last.elapsed() > Duration::from_secs(2);
        let mut stats = self.telemetry.stats.lock().unwrap().clone();
        if idle {
            stats.speed_bytes_per_sec = 0;
        }
        stats
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    /// Probes the endpoint once. Blocks, so call it off the UI thread.
    pub fn ensure_initialized(&self) -> Result<&Meta, OpenError> {
        if let Some(meta) = self.meta.get() {
            return Ok(meta);
        }
        let _guard = self.probe.lock().unwrap();
        if let Some(meta) = self.meta.get() {
            return Ok(meta);
        }
        if self.is_closed() {
            return Err(connect_error("Stream session is closed"));
        }
        let meta = self.probe_and_start().inspect_err(|e| self.telemetry.set_error(&e.message))?;
        {
            let mut stats = self.telemetry.stats.lock().unwrap();
            stats.display_title = meta.display_title.clone();
            stats.format = meta.format;
            stats.supports_range = meta.supports_range;
            stats.total_bytes = meta.total_length;
            stats.resolved_url = meta.resolved_url.clone();
        }
        let meta = self.meta.get_or_init(|| meta);
        // close() may have run while the probe was on the network.
        if self.is_closed() {
            self.release_caches();
            return Err(connect_error("Stream session is closed"));
        }
        Ok(meta)
    }

    fn execute_probe(&self, client: &Client, with_range: bool) -> Result<Response, OpenError> {
        let mut request = origin_request(client, &self.request, self.request.url.trim());
        if with_range {
            request = request.header(header::RANGE, format!("bytes=0-{}", PROBE_BYTES - 1));
        }
        request.send().map_err(|e| connect_error(&describe(&e)))
    }

    fn probe_and_start(&self) -> Result<Meta, OpenError> {
        let client = build_client(&self.request).map_err(|e| connect_error(&describe(&e)))?;
        let client = self.client.get_or_init(|| client);

        let mut response = self.execute_probe(client, true)?;
        // Some endpoints fail as soon as a Range header is present at all.
        if matches!(response.status().as_u16(), 400 | 416 | 501) {
            response = self.execute_probe(client, false)?;
        }

        let status = response.status();
        if !status.is_success() {
            let code = status.as_u16();
            let message = match code {
                401 | 403 => format!(
                    "HTTP {code} (Access denied — check Cookie / Authorization / Referer headers or use Web Catcher)"
                ),
                404 => "HTTP 404 (Download link not found or expired)".to_owned(),
                _ => format!("Server returned HTTP {code}"),
            };
            return Err(OpenError { message, status: Some(code), is_html: false });
        }

        let text = |name: header::HeaderName| {
            response.headers().get(name).map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned())
        };
        let resolved_url = response.url().to_string();
        let content_type = text(header::CONTENT_TYPE);
        let detected_name = sniffer::parse_content_disposition_filename(text(header::CONTENT_DISPOSITION).as_deref())
            .or_else(|| sniffer::extract_url_file_name(Some(&resolved_url)))
            .or_else(|| sniffer::extract_url_file_name(Some(&self.request.url)));
        let display_title = self
            .request
            .title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .or_else(|| detected_name.clone())
            .unwrap_or_else(|| "Stream Video".into());
        let content_range_header = text(header::CONTENT_RANGE);
        let content_range = parse_content_range(content_range_header.as_deref());
        let is_partial = status == StatusCode::PARTIAL_CONTENT && content_range_header.is_some();
        let content_length = text(header::CONTENT_LENGTH).and_then(|v| v.trim().parse::<u64>().ok()).filter(|&n| n > 0);

        let probe = read_at_most(&mut response, PROBE_BYTES).map_err(|e| connect_error(&describe(&e)))?;
        let format = sniffer::sniff(&probe, content_type.as_deref(), detected_name.as_deref(), Some(&resolved_url));
        let mut meta = Meta { supports_range: true, total_length: None, format, resolved_url, display_title };

        if format == ContainerFormat::Html {
            return Err(OpenError {
                message: "Download endpoint returned an HTML page instead of video (login/captcha required — try opening the link in Web Catcher).".into(),
                status: Some(status.as_u16()),
                is_html: true,
            });
        }
        if format.is_adaptive_manifest() {
            return Ok(meta);
        }

        let io_error = |e: io::Error| connect_error(&format!("Could not create the stream buffer: {e}"));
        if is_partial {
            meta.total_length = content_range.total;
            let path = self.config.cache_dir.join(format!("stream_range_{}.tmp", self.id));
            let cache = BlockCache::create(
                &path,
                meta.total_length,
                block_cache::DEFAULT_BLOCK_SIZE,
                self.config.max_range_cache_bytes,
            )
            .map_err(io_error)?;
            let cache = self.blocks.get_or_init(|| cache);
            self.telemetry.record(probe.len() as u64);

            let mut range = self.range.lock().unwrap();
            range.feed(0, &probe, meta.total_length, cache);
            // A server that ignored the end of the probe range is already sending the rest.
            let sends_everything = match (content_range.end, meta.total_length) {
                (Some(end), Some(total)) => end + 1 >= total && (probe.len() as u64) < total,
                _ => false,
            };
            if sends_everything {
                range.connection = Some(Connection::resume(response, probe.len() as u64));
            }
            self.telemetry.stats.lock().unwrap().buffered_bytes = probe.len() as u64;
        } else {
            meta.supports_range = false;
            meta.total_length = content_length;
            let path = self.config.cache_dir.join(format!("stream_seq_{}.tmp", self.id));
            let capacity = safe_ring_capacity(&self.config.cache_dir, self.config.ring_capacity_bytes);
            let ring = RingCache::create(&path, ring_cache::DEFAULT_PINNED_HEADER_BYTES, capacity).map_err(io_error)?;
            let ring = self.ring.get_or_init(|| Arc::new(ring)).clone();
            ring.append(&probe).map_err(io_error)?;
            self.telemetry.record(probe.len() as u64);
            if meta.total_length == Some(probe.len() as u64) {
                ring.mark_eof();
            } else {
                self.start_pump(response, ring.clone(), capacity, meta.total_length);
            }
            self.telemetry.publish_ring(&ring);
        }
        Ok(meta)
    }

    /// Copies the single `200 OK` body into the ring.
    fn start_pump(&self, response: Response, ring: Arc<RingCache>, capacity: u64, total: Option<u64>) {
        let closed = self.closed.clone();
        let reader = self.reader_position.clone();
        let telemetry = self.telemetry.clone();
        let client = self.client.get().cloned();
        let request = self.request.clone();
        // A quarter of the ring stays behind the reader for backward skips.
        let max_lead = capacity - capacity / 4;

        std::thread::spawn(move || {
            let mut response = response;
            let mut buffer = vec![0; CHUNK_BYTES];
            let mut reconnects = 0;
            while !closed.load(Ordering::Relaxed) {
                if ring.bytes_written().saturating_sub(reader.load(Ordering::Relaxed)) > max_lead {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                }
                let failure = match response.read(&mut buffer) {
                    Ok(0) => {
                        ring.mark_eof();
                        break;
                    }
                    Ok(n) => match ring.append(&buffer[..n]) {
                        Ok(()) => {
                            telemetry.record(n as u64);
                            telemetry.publish_ring(&ring);
                            continue;
                        }
                        Err(e) => format!("Could not write the stream buffer: {e}"),
                    },
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => describe(&e),
                };
                if closed.load(Ordering::Relaxed) {
                    break;
                }
                // Servers drop a connection left idle by a long pause: ask again and skip what we have.
                let resumed = (reconnects < MAX_PUMP_RECONNECTS && total.is_some())
                    .then(|| client.as_ref().and_then(|c| reopen_at(c, &request, ring.bytes_written(), &closed)))
                    .flatten();
                reconnects += 1;
                match resumed {
                    Some(next) => response = next,
                    None => {
                        ring.mark_error(format!("Stream connection dropped: {failure}"));
                        telemetry.set_error(failure);
                        break;
                    }
                }
            }
            telemetry.publish_ring(&ring);
        });
    }

    /// Reads at a file offset. `Ok(0)` is the end of the stream.
    pub fn read_at(&self, position: u64, dest: &mut [u8], cancel: &AtomicBool) -> io::Result<usize> {
        let meta = self.ensure_initialized().map_err(io::Error::other)?;
        if self.is_closed() || dest.is_empty() || meta.total_length.is_some_and(|t| position >= t) {
            return Ok(0);
        }
        if meta.supports_range {
            self.read_range(position, dest, cancel)
        } else {
            let Some(ring) = self.ring.get() else { return Ok(0) };
            self.reader_position.store(position, Ordering::Relaxed);
            let n = ring.read_blocking(position, dest, cancel)?;
            self.reader_position.store(position + n as u64, Ordering::Relaxed);
            Ok(n)
        }
    }

    /// Whether the player should be allowed to jump to `offset`.
    ///
    /// Without Range support a far jump means waiting for the whole download. That is only worth it
    /// for MP4 and MOV, whose index can sit at the end; refusing it for the rest (MKV `Cues`,
    /// MPEG-TS duration probing) lets playback start at once.
    pub fn can_seek_to(&self, offset: u64) -> bool {
        let Some(meta) = self.meta.get() else { return false };
        if meta.total_length.is_some_and(|t| offset > t) {
            return false;
        }
        if meta.supports_range {
            return true;
        }
        let Some(ring) = self.ring.get() else { return false };
        if ring.is_evicted(offset) {
            return false;
        }
        let near = offset <= ring.bytes_written() + SEQUENTIAL_WAIT_AHEAD_BYTES;
        near || matches!(meta.format, ContainerFormat::Mp4 | ContainerFormat::Mov)
    }

    fn read_range(&self, position: u64, dest: &mut [u8], cancel: &AtomicBool) -> io::Result<usize> {
        let (Some(cache), Some(meta)) = (self.blocks.get(), self.meta.get()) else { return Ok(0) };
        let total = meta.total_length;
        let max = total.map_or(dest.len(), |t| (t - position).min(dest.len() as u64) as usize);
        let dest = &mut dest[..max];

        let cached = cache.read(position, dest);
        if cached > 0 {
            return Ok(cached);
        }

        // One upstream connection at a time.
        let mut range = self.range.lock().unwrap();
        let cached = cache.read(position, dest);
        if cached > 0 {
            return Ok(cached);
        }

        let stop = || cancel.load(Ordering::Relaxed) || self.is_closed();
        let mut last_error = None;
        for attempt in 1..=MAX_RANGE_RETRIES {
            if stop() {
                break;
            }
            let result = self.connect_range_at(&mut range, position, cache, meta, &stop).and_then(|()| {
                let connection = range.connection.as_mut().ok_or_else(|| io::Error::other("No active stream"))?;
                connection.read(dest, &stop)
            });
            match result {
                Ok(0) => {
                    range.drop_connection();
                    if total.is_none() {
                        return Ok(0);
                    }
                    last_error = Some(io::Error::other(format!("Server ended the stream early at {position}")));
                }
                Ok(n) => {
                    range.feed(position, &dest[..n], total, cache);
                    self.telemetry.record(n as u64);
                    self.publish_range(cache, position + n as u64, total);
                    return Ok(n);
                }
                Err(e) => {
                    range.drop_connection();
                    if stop() {
                        break;
                    }
                    last_error = Some(e);
                }
            }
            sleep_unless(Duration::from_millis(250 * u64::from(attempt)), &stop);
        }
        if stop() {
            return Err(io::Error::other("Stream read cancelled"));
        }
        let message = last_error.map_or_else(|| format!("Failed reading range at {position}"), |e| e.to_string());
        self.telemetry.set_error(&message);
        Err(io::Error::other(message))
    }

    /// Leaves `range.connection` positioned at `target`, reusing it when it is at or just before it.
    fn connect_range_at(
        &self,
        range: &mut RangeState,
        target: u64,
        cache: &BlockCache,
        meta: &Meta,
        stop: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        match range.connection.as_ref().map(|c| c.position) {
            Some(at) if at == target => return Ok(()),
            Some(at) if target > at && target - at <= SMALL_SKIP_DRAIN_BYTES => {
                if self.drain_to(range, target, cache, meta.total_length, stop).is_ok() {
                    return Ok(());
                }
            }
            _ => {}
        }
        range.drop_connection();

        // Start on the block boundary when it is close, so the block can be cached.
        let block = cache.block_size() as u64;
        let block_start = target / block * block;
        let start = if target - block_start <= 64 * 1024 { block_start } else { target };

        let client = self.client.get().ok_or_else(|| io::Error::other("No client"))?;
        let request =
            origin_request(client, &self.request, &meta.resolved_url).header(header::RANGE, format!("bytes={start}-"));
        let mut connection = Connection::request(request, start);
        let status = connection.status(stop)?;
        match status {
            StatusCode::PARTIAL_CONTENT => {}
            // The server ignored Range this time, so these bytes start at the beginning of the file.
            StatusCode::OK => connection.position = 0,
            _ => {
                return Err(io::Error::other(format!("Range request at {start} failed with HTTP {}", status.as_u16())));
            }
        }
        range.connection = Some(connection);
        self.drain_to(range, target, cache, meta.total_length, stop)
    }

    fn drain_to(
        &self,
        range: &mut RangeState,
        target: u64,
        cache: &BlockCache,
        total: Option<u64>,
        stop: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let mut buffer = vec![0; CHUNK_BYTES];
        loop {
            let Some(connection) = range.connection.as_mut() else {
                return Err(io::Error::other("No active stream"));
            };
            let at = connection.position;
            if at >= target {
                return Ok(());
            }
            let want = (target - at).min(buffer.len() as u64) as usize;
            let n = connection.read(&mut buffer[..want], stop)?;
            if n == 0 {
                return Err(io::Error::other(format!("Unexpected EOF draining to {target}")));
            }
            range.feed(at, &buffer[..n], total, cache);
            self.telemetry.record(n as u64);
        }
    }

    fn publish_range(&self, cache: &BlockCache, cursor: u64, total: Option<u64>) {
        let buffered = cache.cached_bytes();
        let mut stats = self.telemetry.stats.lock().unwrap();
        stats.buffered_bytes = buffered;
        stats.stream_cursor_bytes = cursor.max(buffered);
        stats.buffering_complete = total.is_some_and(|t| buffered >= t);
    }

    fn release_caches(&self) {
        if let Some(cache) = self.blocks.get() {
            cache.close();
        }
        if let Some(ring) = self.ring.get() {
            ring.close();
        }
    }

    /// Stops the network work and deletes the buffer files. Never blocks on the network.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        // A read in progress sees `closed` within a moment and lets go of the connection.
        if let Ok(mut range) = self.range.try_lock() {
            range.drop_connection();
        }
        self.release_caches();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

fn connect_error(cause: &str) -> OpenError {
    OpenError { message: format!("Could not connect to download endpoint:\n{cause}"), status: None, is_html: false }
}

fn sleep_unless(duration: Duration, stop: &dyn Fn() -> bool) {
    let until = Instant::now() + duration;
    while Instant::now() < until && !stop() {
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// Asks again for a sequential stream and throws away the bytes already buffered.
fn reopen_at(client: &Client, request: &StreamRequest, skip: u64, closed: &AtomicBool) -> Option<Response> {
    let mut response = origin_request(client, request, request.url.trim()).send().ok()?;
    if response.status() != StatusCode::OK {
        return None;
    }
    let mut remaining = skip;
    let mut buffer = vec![0; CHUNK_BYTES];
    while remaining > 0 {
        if closed.load(Ordering::Relaxed) {
            return None;
        }
        let want = remaining.min(buffer.len() as u64) as usize;
        match response.read(&mut buffer[..want]) {
            Ok(0) => return None,
            Ok(n) => remaining -= n as u64,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some(response)
}

/// Up to 40% of the free space, but at least 32 MB.
fn safe_ring_capacity(cache_dir: &Path, desired: u64) -> u64 {
    let usable = free_space(cache_dir).unwrap_or(desired.saturating_mul(4));
    desired.min((32 * 1024 * 1024).max(usable / 5 * 2))
}

fn free_space(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let _ = std::fs::create_dir_all(dir);
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut available = 0u64;
    // SAFETY: `wide` is NUL-terminated and the out pointer is valid; the other two are optional.
    let ok = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(available)
}

/// Deletes buffer files left behind, for instance by a crash.
pub fn purge_stale_cache_files(cache_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(cache_dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if CACHE_FILE_PREFIXES.iter().any(|p| name.starts_with(p)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

pub fn cache_size(cache_dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(cache_dir) else { return 0 };
    entries.flatten().filter_map(|e| e.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_content_range() {
        let range = parse_content_range(Some("bytes 0-65535/600000"));
        assert_eq!((range.end, range.total), (Some(65535), Some(600_000)));
        let range = parse_content_range(Some("BYTES 0-9/*"));
        assert_eq!((range.end, range.total), (Some(9), None));
        let range = parse_content_range(Some("nonsense"));
        assert_eq!((range.end, range.total), (None, None));
    }

    #[test]
    fn typed_cookie_goes_to_the_origin_host_only_and_merges_with_the_jar() {
        let cookies = SessionCookies {
            jar: Jar::default(),
            typed: Some("a=typed; b=2".into()),
            origin_host: Some("origin.test".into()),
        };
        let origin = Url::parse("http://origin.test/x").unwrap();
        let other = Url::parse("http://cdn.test/x").unwrap();
        assert_eq!(cookies.cookies(&origin).unwrap(), "a=typed; b=2");
        assert!(cookies.cookies(&other).is_none());

        let set = [HeaderValue::from_static("a=server; Path=/")];
        cookies.set_cookies(&mut set.iter(), &origin);
        assert_eq!(cookies.cookies(&origin).unwrap(), "b=2; a=server");
    }
}
