mod support;

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use streamplay_core::bridge::Bridge;
use streamplay_core::request::StreamRequest;
use streamplay_core::session::{Session, SessionConfig};
use streamplay_core::sniffer::ContainerFormat;
use support::{Reply, Server};

struct CacheDir(PathBuf);

impl CacheDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("sp_it_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn file_count(&self) -> usize {
        std::fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for CacheDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn payload(size: usize, signature: &[u8]) -> Vec<u8> {
    let mut data: Vec<u8> = (0..size).map(|i| ((i * 31 + 7) ^ (i >> 9)) as u8).collect();
    data[..signature.len()].copy_from_slice(signature);
    data
}

fn mkv(size: usize) -> Vec<u8> {
    payload(size, b"\x1A\x45\xDF\xA3\x9F\x42\x82matroska")
}

fn mp4(size: usize) -> Vec<u8> {
    payload(size, b"\x00\x00\x00\x20ftypisom")
}

fn session(url: String, cache: &CacheDir) -> Session {
    Session::new(StreamRequest::new(url), SessionConfig::new(&cache.0))
}

fn read_range(session: &Session, from: usize, length: usize) -> Vec<u8> {
    let never = AtomicBool::new(false);
    let mut out = vec![0; length];
    let mut got = 0;
    while got < length {
        let n = session.read_at((from + got) as u64, &mut out[got..], &never).unwrap();
        assert!(n > 0, "early end at {}", from + got);
        got += n;
    }
    out
}

#[test]
fn streams_a_no_range_200_endpoint_and_rewinds_from_the_cache() {
    let body = mkv(300_000);
    let served = body.clone();
    let server = Server::start(move |request| {
        if request.method == "HEAD" {
            return Reply::new(405);
        }
        // Ignores Range and always sends an attachment.
        Reply::new(200)
            .header("Content-Type", "application/octet-stream")
            .header("Content-Disposition", "attachment; filename=\"Sample.Episode.mkv\"")
            .body(served.clone())
    });
    let cache = CacheDir::new("seq");
    let session = session(server.url("/api/download?fileId=1234"), &cache);

    let meta = session.ensure_initialized().unwrap();
    assert!(!meta.supports_range);
    assert_eq!(meta.format, ContainerFormat::Mkv);
    assert_eq!(meta.display_title, "Sample.Episode.mkv");
    assert_eq!(meta.total_length, Some(body.len() as u64));
    assert_eq!(read_range(&session, 0, body.len()), body);

    // A rewind is served from the buffer: still a single request, and never a HEAD.
    assert_eq!(read_range(&session, 1024, 4096), body[1024..5120]);
    assert_eq!(server.requests().len(), 1);
    assert!(server.requests().iter().all(|r| r.method == "GET"));

    session.close();
    assert_eq!(cache.file_count(), 0);
}

#[test]
fn follows_redirects_with_cookies_and_seeks_to_the_tail_of_a_range_endpoint() {
    let body = mp4(600_000);
    let served = body.clone();
    let server = Server::start(move |request| {
        if request.method == "HEAD" {
            return Reply::new(403);
        }
        if request.target.starts_with("/download") {
            return Reply::new(302)
                .header("Set-Cookie", "dl_token=valid99; Path=/")
                .header("Location", "/cdn/blob?id=55");
        }
        if !request.header("Cookie").unwrap_or("").contains("dl_token=valid99") {
            return Reply::new(403);
        }
        Reply::partial(request, &served).header("Content-Disposition", "attachment; filename=\"movie.mp4\"")
    });
    let cache = CacheDir::new("range");
    let session = session(server.url("/download?id=55"), &cache);

    let meta = session.ensure_initialized().unwrap();
    assert!(meta.supports_range);
    assert_eq!(meta.format, ContainerFormat::Mp4);
    assert_eq!(meta.display_title, "movie.mp4");
    assert_eq!(meta.total_length, Some(body.len() as u64));

    // The MP4 index near the end, then the start again, each read up to a block or file boundary.
    assert_eq!(read_range(&session, 580_000, 20_000), body[580_000..]);
    assert_eq!(read_range(&session, 0, 262_144), body[..262_144]);
    // Both blocks are now cached: reading them again asks the server nothing.
    let before = server.requests().len();
    assert_eq!(read_range(&session, 580_000, 16_384), body[580_000..596_384]);
    assert_eq!(server.requests().len(), before);

    session.close();
    assert_eq!(cache.file_count(), 0);
}

#[test]
fn retries_without_range_when_the_server_rejects_it() {
    let body = mkv(120_000);
    let served = body.clone();
    let server = Server::start(move |request| {
        if request.header("Range").is_some() {
            return Reply::new(501);
        }
        Reply::new(200).header("Content-Type", "application/octet-stream").body(served.clone())
    });
    let cache = CacheDir::new("501");
    let session = session(server.url("/stream"), &cache);

    let meta = session.ensure_initialized().unwrap();
    assert!(!meta.supports_range);
    assert_eq!(meta.format, ContainerFormat::Mkv);
    assert_eq!(read_range(&session, 10_000, 4096), body[10_000..14_096]);
}

#[test]
fn rejects_an_html_login_page_with_a_friendly_error() {
    let server = Server::start(|_| {
        Reply::new(200)
            .header("Content-Type", "text/html")
            .body("<!DOCTYPE html><html><body>Please sign in</body></html>")
    });
    let cache = CacheDir::new("html");
    let error = session(server.url("/download/secret.mkv"), &cache).ensure_initialized().unwrap_err();
    assert!(error.is_html);
    assert!(error.message.contains("Web Catcher"));
}

#[test]
fn explains_access_denied_and_missing_links() {
    let server = Server::start(|request| Reply::new(if request.target == "/gone" { 404 } else { 403 }));
    let cache = CacheDir::new("status");
    let denied = session(server.url("/private"), &cache).ensure_initialized().unwrap_err();
    assert_eq!(denied.status, Some(403));
    assert!(denied.message.contains("Cookie"));
    let gone = session(server.url("/gone"), &cache).ensure_initialized().unwrap_err();
    assert!(gone.message.contains("not found or expired"));
}

#[test]
fn a_later_range_request_answered_with_200_still_returns_the_right_bytes() {
    let body = mkv(900_000);
    let served = body.clone();
    let count = AtomicUsize::new(0);
    let server = Server::start(move |request| {
        if count.fetch_add(1, Ordering::SeqCst) == 0 {
            Reply::partial(request, &served)
        } else {
            Reply::new(200).body(served.clone())
        }
    });
    let cache = CacheDir::new("late200");
    let session = session(server.url("/v"), &cache);
    assert!(session.ensure_initialized().unwrap().supports_range);
    assert_eq!(read_range(&session, 500_000, 8_000), body[500_000..508_000]);
}

#[test]
fn the_download_waits_for_a_slow_reader_instead_of_overwriting_unread_bytes() {
    // 2 MB pinned header plus a 1 MB ring: far smaller than the file.
    let body = mkv(12 * 1024 * 1024);
    let served = body.clone();
    let server = Server::start(move |_| Reply::new(200).body(served.clone()));
    let cache = CacheDir::new("backpressure");
    let mut config = SessionConfig::new(&cache.0);
    config.ring_capacity_bytes = 1024 * 1024;
    let session = Session::new(StreamRequest::new(server.url("/v")), config);
    session.ensure_initialized().unwrap();

    std::thread::sleep(Duration::from_millis(600));
    assert!(session.stats().stream_cursor_bytes < 4 * 1024 * 1024, "the download ran ahead");
    assert_eq!(read_range(&session, 0, body.len()), body);
    assert!(!session.can_seek_to(3 * 1024 * 1024), "that part has scrolled out");
    assert!(session.can_seek_to(1024), "the header stays");
}

fn small_ring_session(url: String, cache: &CacheDir, ring_megabytes: u64) -> Session {
    let mut config = SessionConfig::new(&cache.0);
    config.ring_capacity_bytes = ring_megabytes * 1024 * 1024;
    Session::new(StreamRequest::new(url), config)
}

#[test]
fn reading_behind_the_buffer_downloads_the_file_again() {
    let body = mp4(8 * 1024 * 1024);
    let served = body.clone();
    let server = Server::start(move |_| Reply::new(200).body(served.clone()));
    let cache = CacheDir::new("again");
    let session = small_ring_session(server.url("/v"), &cache, 1);
    session.ensure_initialized().unwrap();

    // An MP4 with its index at the end makes the player jump there and then come back.
    let tail = body.len() - 4096;
    assert_eq!(read_range(&session, tail, 4096), body[tail..]);
    assert!(session.can_seek_to(3 * 1024 * 1024));
    let from = 5 * 1024 * 1024 / 2;
    assert_eq!(read_range(&session, from, 1024 * 1024), body[from..from + 1024 * 1024]);
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn a_file_that_fits_the_buffer_downloads_without_waiting_for_the_reader() {
    let body = mkv(3 * 1024 * 1024);
    let served = body.clone();
    let server = Server::start(move |_| Reply::new(200).body(served.clone()));
    let cache = CacheDir::new("fits");
    let session = small_ring_session(server.url("/v"), &cache, 4);
    session.ensure_initialized().unwrap();

    let deadline = Instant::now() + Duration::from_secs(10);
    while !session.stats().buffering_complete && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(session.stats().buffering_complete);
}

/// No Range support, and the n-th reply hangs up after `n * step` bytes.
fn dropping_server(body: Vec<u8>, step: usize) -> Server {
    let count = AtomicUsize::new(0);
    Server::start(move |_| {
        let sent = body.len().min((count.fetch_add(1, Ordering::SeqCst) + 1) * step);
        Reply::new(200).header("Content-Length", body.len()).body(&body[..sent])
    })
}

#[test]
fn a_dropped_download_that_cannot_seek_is_resumed() {
    let body = mkv(1024 * 1024);
    let server = dropping_server(body.clone(), body.len() / 2);
    let cache = CacheDir::new("dropped");
    let session = session(server.url("/v"), &cache);
    assert_eq!(read_range(&session, 0, body.len()), body);
    assert_eq!(server.requests().len(), 2);
}

#[test]
fn a_connection_that_keeps_dropping_is_retried_as_long_as_it_gets_further() {
    let body = mkv(1024 * 1024);
    let server = dropping_server(body.clone(), body.len() / 8);
    let cache = CacheDir::new("flaky");
    let session = session(server.url("/v"), &cache);
    assert_eq!(read_range(&session, 0, body.len()), body);
    assert_eq!(server.requests().len(), 8);
}

#[test]
fn keeps_authorization_and_the_typed_cookie_off_other_hosts() {
    let body = mkv(100_000);
    let served = body.clone();
    let cdn = Server::start(move |request| Reply::partial(request, &served));
    let elsewhere = format!("http://localhost:{}/blob", cdn.port);
    let origin = Server::start(move |_| Reply::new(302).header("Location", &elsewhere));
    let cache = CacheDir::new("auth");

    let mut request = StreamRequest::new(origin.url("/dl"));
    request.authorization = Some("Bearer secret".into());
    request.cookie = Some("sid=secret".into());
    request.referer = Some("http://page.test/".into());
    let session = Session::new(request, SessionConfig::new(&cache.0));
    session.ensure_initialized().unwrap();
    assert_eq!(read_range(&session, 70_000, 1_000), body[70_000..71_000]);

    let first = &origin.requests()[0];
    assert_eq!(first.header("Authorization"), Some("Bearer secret"));
    assert_eq!(first.header("Cookie"), Some("sid=secret"));
    for request in cdn.requests() {
        assert_eq!(request.header("Authorization"), None);
        assert_eq!(request.header("Cookie"), None);
        assert_eq!(request.header("Referer"), Some("http://page.test/"));
    }
}

#[test]
fn closing_does_not_wait_for_a_stalled_server() {
    let body = mkv(200_000);
    let served = body.clone();
    // Promises more than it sends and then keeps the connection open.
    let server = Server::start(move |_| {
        std::thread::sleep(Duration::from_millis(200));
        Reply::new(200).header("Content-Length", 1_000_000).body(served.clone())
    });
    let cache = CacheDir::new("stall");
    let session = Arc::new(session(server.url("/v"), &cache));
    session.ensure_initialized().unwrap();
    let started = Instant::now();
    session.close();
    assert!(started.elapsed() < Duration::from_secs(2));
    assert_eq!(cache.file_count(), 0);
}

#[test]
fn the_local_bridge_serves_an_inline_mkv_to_external_players() {
    let body = mkv(90_000);
    let served = body.clone();
    let server = Server::start(move |_| {
        Reply::new(200)
            .header("Content-Type", "application/octet-stream")
            .header("Content-Disposition", "attachment; filename=\"video.mkv\"")
            .body(served.clone())
    });
    let cache = CacheDir::new("bridge");
    let session = Arc::new(session(server.url("/dl"), &cache));
    let bridge = Bridge::start(session.clone()).unwrap();
    let url = bridge.url();
    assert!(url.starts_with("http://127.0.0.1:") && url.ends_with("/stream.mkv"), "{url}");

    let mut response = reqwest::blocking::get(&url).unwrap();
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["content-type"], "video/x-matroska");
    assert_eq!(response.headers()["content-disposition"], "inline");
    let mut bytes = Vec::new();
    response.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, body);
    bridge.close();
}
