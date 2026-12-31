//! Feeds a [`Session`] to mpv through its custom stream protocol, the counterpart of the Android
//! `DownloadEndpointDataSource`.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use streamplay_core::session::Session;

use super::ffi::{MPV_ERROR_GENERIC, MPV_ERROR_LOADING_FAILED, MPV_ERROR_UNSUPPORTED, MpvStreamCbInfo};

pub const PROTOCOL: &str = "splay";

/// Which session each `splay://<number>` address belongs to.
#[derive(Default)]
pub struct Streams {
    next: AtomicU64,
    current: Mutex<Option<(u64, Arc<Session>)>>,
}

impl Streams {
    /// Registers the session and returns the address to load.
    pub fn publish(&self, session: Arc<Session>) -> String {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        *self.current.lock().unwrap() = Some((number, session));
        format!("{PROTOCOL}://{number}")
    }

    pub fn clear(&self) {
        *self.current.lock().unwrap() = None;
    }

    fn find(&self, uri: &str) -> Option<Arc<Session>> {
        let number: u64 = uri.strip_prefix(PROTOCOL)?.strip_prefix("://")?.parse().ok()?;
        let current = self.current.lock().unwrap();
        current.as_ref().filter(|(n, _)| *n == number).map(|(_, s)| s.clone())
    }
}

struct Cookie {
    session: Arc<Session>,
    position: AtomicU64,
    cancelled: AtomicBool,
}

/// # Safety
/// `user_data` must be a `Streams` that outlives the mpv handle, and `info` valid for writes.
pub unsafe extern "C" fn open(user_data: *mut c_void, uri: *mut c_char, info: *mut MpvStreamCbInfo) -> c_int {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: guaranteed by the caller; `uri` is a NUL-terminated string from mpv.
        let (streams, uri) = unsafe { (&*user_data.cast::<Streams>(), CStr::from_ptr(uri)) };
        let Some(session) = streams.find(&uri.to_string_lossy()) else { return MPV_ERROR_LOADING_FAILED };
        let cookie = Box::new(Cookie { session, position: AtomicU64::new(0), cancelled: AtomicBool::new(false) });
        // SAFETY: mpv passes a valid struct to fill in.
        unsafe {
            *info = MpvStreamCbInfo {
                cookie: Box::into_raw(cookie).cast(),
                read_fn: Some(read),
                seek_fn: Some(seek),
                size_fn: Some(size),
                close_fn: Some(close),
                cancel_fn: Some(cancel),
            };
        }
        0
    }))
    .unwrap_or(MPV_ERROR_LOADING_FAILED)
}

/// # Safety
/// `cookie` must come from [`open`] and `buffer` hold `length` writable bytes.
unsafe extern "C" fn read(cookie: *mut c_void, buffer: *mut c_char, length: u64) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: guaranteed by mpv's stream callback contract.
        let (cookie, dest) = unsafe {
            let length = usize::try_from(length).unwrap_or(usize::MAX).min(1 << 20);
            (&*cookie.cast::<Cookie>(), std::slice::from_raw_parts_mut(buffer.cast::<u8>(), length))
        };
        let position = cookie.position.load(Ordering::Relaxed);
        match cookie.session.read_at(position, dest, &cookie.cancelled) {
            Ok(n) => {
                cookie.position.store(position + n as u64, Ordering::Relaxed);
                n as i64
            }
            Err(_) => -1,
        }
    }))
    .unwrap_or(-1)
}

/// # Safety
/// `cookie` must come from [`open`].
unsafe extern "C" fn seek(cookie: *mut c_void, offset: i64) -> i64 {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: guaranteed by mpv's stream callback contract.
        let cookie = unsafe { &*cookie.cast::<Cookie>() };
        match u64::try_from(offset) {
            Ok(to) if to == 0 || cookie.session.can_seek_to(to) => {
                cookie.position.store(to, Ordering::Relaxed);
                offset
            }
            _ => MPV_ERROR_UNSUPPORTED,
        }
    }))
    .unwrap_or(MPV_ERROR_GENERIC)
}

/// # Safety
/// `cookie` must come from [`open`].
unsafe extern "C" fn size(cookie: *mut c_void) -> i64 {
    // SAFETY: guaranteed by mpv's stream callback contract.
    let cookie = unsafe { &*cookie.cast::<Cookie>() };
    let total = cookie.session.meta().and_then(|m| m.total_length);
    total.and_then(|t| i64::try_from(t).ok()).unwrap_or(MPV_ERROR_UNSUPPORTED)
}

/// # Safety
/// `cookie` must come from [`open`] and not be used again.
unsafe extern "C" fn close(cookie: *mut c_void) {
    // SAFETY: mpv calls this exactly once, after all other callbacks.
    drop(unsafe { Box::from_raw(cookie.cast::<Cookie>()) });
}

/// # Safety
/// `cookie` must come from [`open`].
unsafe extern "C" fn cancel(cookie: *mut c_void) {
    // SAFETY: guaranteed by mpv's stream callback contract.
    unsafe { &*cookie.cast::<Cookie>() }.cancelled.store(true, Ordering::Relaxed);
}
