//! Rolling disk buffer for servers that ignore HTTP Range and only send the file from the start.
//!
//! The first 2 MB stay for good so the container header remains readable; everything after goes
//! into a circular window, so short backward skips need no new request.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

pub const DEFAULT_PINNED_HEADER_BYTES: u64 = 2 * 1024 * 1024;
pub const DEFAULT_RING_CAPACITY_BYTES: u64 = 256 * 1024 * 1024;
const WAIT_TIMEOUT: Duration = Duration::from_secs(30);

struct Inner {
    file: Option<File>,
    written: u64,
    eof: bool,
    error: Option<String>,
}

pub struct RingCache {
    path: PathBuf,
    header_bytes: u64,
    capacity: u64,
    inner: Mutex<Inner>,
    data_available: Condvar,
}

impl RingCache {
    pub fn create(path: &Path, header_bytes: u64, capacity: u64) -> io::Result<Self> {
        assert!(header_bytes > 0 && capacity > 0);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path)?;
        Ok(Self {
            path: path.to_owned(),
            header_bytes,
            capacity,
            inner: Mutex::new(Inner { file: Some(file), written: 0, eof: false, error: None }),
            data_available: Condvar::new(),
        })
    }

    pub fn bytes_written(&self) -> u64 {
        self.inner.lock().unwrap().written
    }

    pub fn is_eof(&self) -> bool {
        self.inner.lock().unwrap().eof
    }

    /// The lowest offset from which everything up to the newest byte is still held.
    pub fn valid_start(&self) -> u64 {
        let written = self.bytes_written();
        if written <= self.header_bytes + self.capacity { 0 } else { written - self.capacity }
    }

    pub fn disk_bytes_used(&self) -> u64 {
        self.bytes_written().min(self.header_bytes + self.capacity)
    }

    /// Whether `offset` has already scrolled out of the window.
    pub fn is_evicted(&self, offset: u64) -> bool {
        let written = self.bytes_written();
        offset >= self.header_bytes && offset < written.saturating_sub(self.capacity).max(self.header_bytes)
    }

    pub fn append(&self, mut data: &[u8]) -> io::Result<()> {
        let mut inner = self.inner.lock().unwrap();
        while !data.is_empty() {
            let position = inner.written;
            let (file_position, room) = if position < self.header_bytes {
                (position, self.header_bytes - position)
            } else {
                let relative = (position - self.header_bytes) % self.capacity;
                (self.header_bytes + relative, self.capacity - relative)
            };
            let chunk = data.len().min(room.min(usize::MAX as u64) as usize);
            let Some(file) = inner.file.as_mut() else { return Ok(()) };
            file.seek(SeekFrom::Start(file_position))?;
            file.write_all(&data[..chunk])?;
            inner.written += chunk as u64;
            data = &data[chunk..];
        }
        self.data_available.notify_all();
        Ok(())
    }

    pub fn mark_eof(&self) {
        self.inner.lock().unwrap().eof = true;
        self.data_available.notify_all();
    }

    pub fn mark_error(&self, message: impl Into<String>) {
        self.inner.lock().unwrap().error.get_or_insert_with(|| message.into());
        self.data_available.notify_all();
    }

    /// Waits until at least one byte is at `offset`. `Ok(0)` is the end of the stream.
    pub fn read_blocking(&self, offset: u64, dest: &mut [u8], cancel: &AtomicBool) -> io::Result<usize> {
        if dest.is_empty() {
            return Ok(0);
        }
        let mut inner = self.inner.lock().unwrap();
        // The limit is on silence, not on the whole wait: an index at the end of a large file is
        // many minutes of download away.
        let mut deadline = Instant::now() + WAIT_TIMEOUT;
        let mut seen = inner.written;
        loop {
            if inner.written > seen {
                seen = inner.written;
                deadline = Instant::now() + WAIT_TIMEOUT;
            }
            if inner.file.is_none() {
                return Ok(0);
            }
            if cancel.load(Ordering::Relaxed) {
                return Err(io::Error::other("Stream read cancelled"));
            }
            if offset < inner.written {
                return self.read_available(&mut inner, offset, dest);
            }
            if let Some(error) = &inner.error {
                return Err(io::Error::other(error.clone()));
            }
            if inner.eof {
                return Ok(0);
            }
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("Timed out waiting for stream buffer at byte {offset}"),
                ));
            }
            inner = self.data_available.wait_timeout(inner, Duration::from_millis(100)).unwrap().0;
        }
    }

    fn read_available(&self, inner: &mut Inner, offset: u64, dest: &mut [u8]) -> io::Result<usize> {
        let written = inner.written;
        let (file_position, available) = if offset < self.header_bytes {
            (offset, written.min(self.header_bytes) - offset)
        } else {
            let valid_from = written.saturating_sub(self.capacity).max(self.header_bytes);
            if offset < valid_from {
                return Err(io::Error::other(format!(
                    "Offset {offset} scrolled out of rolling stream buffer (available from {valid_from})"
                )));
            }
            let relative = (offset - self.header_bytes) % self.capacity;
            (self.header_bytes + relative, (self.capacity - relative).min(written - offset))
        };
        let want = dest.len().min(available.min(usize::MAX as u64) as usize);
        let Some(file) = inner.file.as_mut() else { return Ok(0) };
        file.seek(SeekFrom::Start(file_position))?;
        file.read_exact(&mut dest[..want])?;
        Ok(want)
    }

    pub fn close(&self) {
        let mut inner = self.inner.lock().unwrap();
        if inner.file.take().is_some() {
            let _ = fs::remove_file(&self.path);
        }
        drop(inner);
        self.data_available.notify_all();
    }
}

impl Drop for RingCache {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_header_and_evicts_old_middle_slices() {
        let path = std::env::temp_dir().join(format!("sp_ring_test_{}.tmp", std::process::id()));
        let cache = RingCache::create(&path, 100, 200).unwrap();
        let payload: Vec<u8> = (0..500u32).map(|i| (i % 127) as u8).collect();
        cache.append(&payload).unwrap();
        cache.mark_eof();

        assert_eq!(cache.valid_start(), 300);
        assert_eq!(cache.disk_bytes_used(), 300);

        let never = AtomicBool::new(false);
        let read_exact = |from: usize, len: usize| {
            let mut out = vec![0; len];
            let mut total = 0;
            while total < len {
                let n = cache.read_blocking((from + total) as u64, &mut out[total..], &never).unwrap();
                assert!(n > 0);
                total += n;
            }
            out
        };
        assert_eq!(read_exact(0, 100), payload[0..100]);
        assert_eq!(read_exact(300, 200), payload[300..500]);
        assert!(cache.is_evicted(150));
        assert!(cache.read_blocking(150, &mut [0; 16], &never).is_err());
        assert_eq!(cache.read_blocking(500, &mut [0; 16], &never).unwrap(), 0);

        cache.close();
        assert!(!path.exists());
    }
}
