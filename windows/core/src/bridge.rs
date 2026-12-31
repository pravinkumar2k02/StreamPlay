//! Loopback HTTP server that hands the stream to an external player with clean inline headers,
//! the sniffed MIME type and the same temporary cache.

use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::session::{Meta, OpenError, Session};

pub struct Bridge {
    port: u16,
    session: Arc<Session>,
    closed: Arc<AtomicBool>,
    clients: Arc<Mutex<Vec<TcpStream>>>,
}

impl Bridge {
    pub fn start(session: Arc<Session>) -> Result<Self, OpenError> {
        session.ensure_initialized()?;
        let failed = |e: io::Error| OpenError {
            message: format!("Could not start the local bridge: {e}"),
            status: None,
            is_html: false,
        };
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        let closed = Arc::new(AtomicBool::new(false));
        let clients: Arc<Mutex<Vec<TcpStream>>> = Arc::default();

        let (accept_session, accept_closed, accept_clients) = (session.clone(), closed.clone(), clients.clone());
        std::thread::spawn(move || {
            for socket in listener.incoming() {
                if accept_closed.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(socket) = socket else { continue };
                if let Ok(handle) = socket.try_clone() {
                    let mut clients = accept_clients.lock().unwrap();
                    clients.retain(|c| c.peer_addr().is_ok());
                    clients.push(handle);
                }
                let (session, closed) = (accept_session.clone(), accept_closed.clone());
                std::thread::spawn(move || {
                    // A player disconnecting to seek is normal.
                    let _ = handle_client(socket, &session, &closed);
                });
            }
        });
        Ok(Self { port, session, closed, clients })
    }

    pub fn url(&self) -> String {
        let extension = self.session.meta().map_or("mp4", |m| m.format.extension());
        format!("http://127.0.0.1:{}/stream.{extension}", self.port)
    }

    pub fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        // Wake the accept loop so it can see the flag.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        for client in self.clients.lock().unwrap().drain(..) {
            let _ = client.shutdown(Shutdown::Both);
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.close();
    }
}

fn handle_client(mut socket: TcpStream, session: &Session, closed: &AtomicBool) -> io::Result<()> {
    socket.set_read_timeout(Some(Duration::from_secs(15)))?;
    let mut reader = BufReader::new(socket.try_clone()?);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let method = request_line.split(' ').next().unwrap_or("").to_owned();

    let mut range = None;
    for _ in 0..100 {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("range")
        {
            range = Some(value.trim().to_owned());
        }
    }

    if method != "GET" && method != "HEAD" {
        let message = "Method Not Allowed";
        return write!(
            socket,
            "HTTP/1.1 405 {message}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{message}",
            message.len()
        );
    }
    let Some(Meta { supports_range, total_length, format, .. }) = session.meta() else { return Ok(()) };
    let mime = format.mime_type();

    match *total_length {
        Some(total) if *supports_range => {
            let Some((first, last, partial)) = parse_range(range.as_deref(), total) else {
                return write!(
                    socket,
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
            };
            let status = if partial {
                format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {first}-{last}/{total}\r\n")
            } else {
                "HTTP/1.1 200 OK\r\n".to_owned()
            };
            let length = last + 1 - first;
            write!(
                socket,
                "{status}Content-Type: {mime}\r\nContent-Length: {length}\r\nAccept-Ranges: bytes\r\nContent-Disposition: inline\r\nConnection: close\r\n\r\n"
            )?;
            if method == "GET" {
                stream_bytes(&mut socket, session, first, length, closed)?;
            }
        }
        total => {
            let length = total.map(|t| format!("Content-Length: {t}\r\n")).unwrap_or_default();
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\n{length}Accept-Ranges: none\r\nContent-Disposition: inline\r\nConnection: close\r\n\r\n"
            )?;
            if method == "GET" {
                stream_bytes(&mut socket, session, 0, total.unwrap_or(u64::MAX), closed)?;
            }
        }
    }
    socket.flush()
}

fn stream_bytes(
    out: &mut TcpStream,
    session: &Session,
    start: u64,
    length: u64,
    closed: &AtomicBool,
) -> io::Result<()> {
    let mut buffer = vec![0; 64 * 1024];
    let mut position = start;
    let mut remaining = length;
    while remaining > 0 {
        let want = remaining.min(buffer.len() as u64) as usize;
        let n = session.read_at(position, &mut buffer[..want], closed)?;
        if n == 0 {
            break;
        }
        out.write_all(&buffer[..n])?;
        position += n as u64;
        remaining -= n as u64;
    }
    Ok(())
}

/// `(first, last, is_partial)`, or `None` for a range that cannot be satisfied.
fn parse_range(header: Option<&str>, total: u64) -> Option<(u64, u64, bool)> {
    let whole = Some((0, total - 1, false));
    let Some(spec) = header.and_then(|h| h.strip_prefix("bytes=")) else { return whole };
    let spec = spec.split(',').next().unwrap_or("").trim();
    let Some((first, last)) = spec.split_once('-') else { return whole };
    let (first, last) = (first.trim(), last.trim());
    if first.is_empty() {
        let suffix: u64 = last.parse().ok()?;
        return (suffix > 0).then(|| (total.saturating_sub(suffix), total - 1, true));
    }
    let first: u64 = first.parse().ok()?;
    let last: u64 = if last.is_empty() { total - 1 } else { last.parse().ok()? };
    (first < total && first <= last).then(|| (first, last.min(total - 1), true))
}

#[cfg(test)]
mod tests {
    use super::parse_range;

    #[test]
    fn parses_ranges() {
        assert_eq!(parse_range(None, 100), Some((0, 99, false)));
        assert_eq!(parse_range(Some("bytes=10-"), 100), Some((10, 99, true)));
        assert_eq!(parse_range(Some("bytes=10-500"), 100), Some((10, 99, true)));
        assert_eq!(parse_range(Some("bytes=-5"), 100), Some((95, 99, true)));
        assert_eq!(parse_range(Some("bytes=100-"), 100), None);
        assert_eq!(parse_range(Some("bytes=9-2"), 100), None);
    }
}
