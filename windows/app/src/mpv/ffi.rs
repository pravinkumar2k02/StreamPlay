//! The part of the libmpv C API the player uses, loaded from `libmpv-2.dll` at run time.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::path::Path;

pub const MPV_FORMAT_STRING: c_int = 1;
pub const MPV_EVENT_NONE: c_int = 0;
pub const MPV_EVENT_SHUTDOWN: c_int = 1;
pub const MPV_EVENT_LOG_MESSAGE: c_int = 2;
pub const MPV_EVENT_START_FILE: c_int = 6;
pub const MPV_EVENT_END_FILE: c_int = 7;
pub const MPV_EVENT_FILE_LOADED: c_int = 8;
pub const MPV_EVENT_PROPERTY_CHANGE: c_int = 22;
pub const MPV_END_FILE_REASON_ERROR: c_int = 4;
pub const MPV_ERROR_UNSUPPORTED: i64 = -18;
pub const MPV_ERROR_LOADING_FAILED: c_int = -13;
pub const MPV_ERROR_GENERIC: i64 = -20;

pub const MPV_RENDER_PARAM_API_TYPE: c_int = 1;
pub const MPV_RENDER_PARAM_OPENGL_INIT_PARAMS: c_int = 2;
pub const MPV_RENDER_PARAM_OPENGL_FBO: c_int = 3;
pub const MPV_RENDER_PARAM_FLIP_Y: c_int = 4;
pub const MPV_RENDER_UPDATE_FRAME: u64 = 1;

pub enum MpvHandle {}
pub enum MpvRenderContext {}

#[repr(C)]
pub struct MpvEvent {
    pub event_id: c_int,
    pub error: c_int,
    pub reply_userdata: u64,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvEventProperty {
    pub name: *const c_char,
    pub format: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvEventLogMessage {
    pub prefix: *const c_char,
    pub level: *const c_char,
    pub text: *const c_char,
    pub log_level: c_int,
}

#[repr(C)]
pub struct MpvEventEndFile {
    pub reason: c_int,
    pub error: c_int,
}

#[repr(C)]
pub struct MpvRenderParam {
    pub kind: c_int,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct MpvOpenglInitParams {
    pub get_proc_address: unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void,
    pub get_proc_address_ctx: *mut c_void,
}

#[repr(C)]
pub struct MpvOpenglFbo {
    pub fbo: c_int,
    pub w: c_int,
    pub h: c_int,
    pub internal_format: c_int,
}

#[repr(C)]
pub struct MpvStreamCbInfo {
    pub cookie: *mut c_void,
    pub read_fn: Option<unsafe extern "C" fn(*mut c_void, *mut c_char, u64) -> i64>,
    pub seek_fn: Option<unsafe extern "C" fn(*mut c_void, i64) -> i64>,
    pub size_fn: Option<unsafe extern "C" fn(*mut c_void) -> i64>,
    pub close_fn: Option<unsafe extern "C" fn(*mut c_void)>,
    pub cancel_fn: Option<unsafe extern "C" fn(*mut c_void)>,
}

pub type StreamOpenFn = unsafe extern "C" fn(*mut c_void, *mut c_char, *mut MpvStreamCbInfo) -> c_int;
pub type WakeupFn = unsafe extern "C" fn(*mut c_void);

macro_rules! api {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        pub struct Api {
            $(pub $name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            /// Keeps the DLL mapped for as long as the function pointers are used.
            _library: libloading::Library,
        }

        impl Api {
            pub fn load(path: &Path) -> Result<Self, libloading::Error> {
                // SAFETY: loading libmpv runs only its own initialisation, and every symbol is
                // declared with the signature from mpv's headers.
                unsafe {
                    let library = libloading::Library::new(path)?;
                    Ok(Self {
                        $($name: *library.get(concat!(stringify!($name), "\0").as_bytes())?,)*
                        _library: library,
                    })
                }
            }
        }
    };
}

api! {
    mpv_create: fn() -> *mut MpvHandle;
    mpv_initialize: fn(*mut MpvHandle) -> c_int;
    mpv_terminate_destroy: fn(*mut MpvHandle);
    mpv_set_option_string: fn(*mut MpvHandle, *const c_char, *const c_char) -> c_int;
    mpv_set_property_async: fn(*mut MpvHandle, u64, *const c_char, c_int, *mut c_void) -> c_int;
    mpv_command_async: fn(*mut MpvHandle, u64, *const *const c_char) -> c_int;
    mpv_observe_property: fn(*mut MpvHandle, u64, *const c_char, c_int) -> c_int;
    mpv_wait_event: fn(*mut MpvHandle, f64) -> *mut MpvEvent;
    mpv_set_wakeup_callback: fn(*mut MpvHandle, Option<WakeupFn>, *mut c_void);
    mpv_request_log_messages: fn(*mut MpvHandle, *const c_char) -> c_int;
    mpv_error_string: fn(c_int) -> *const c_char;
    mpv_stream_cb_add_ro: fn(*mut MpvHandle, *const c_char, *mut c_void, StreamOpenFn) -> c_int;
    mpv_render_context_create: fn(*mut *mut MpvRenderContext, *mut MpvHandle, *mut MpvRenderParam) -> c_int;
    mpv_render_context_set_update_callback: fn(*mut MpvRenderContext, Option<WakeupFn>, *mut c_void);
    mpv_render_context_update: fn(*mut MpvRenderContext) -> u64;
    mpv_render_context_render: fn(*mut MpvRenderContext, *mut MpvRenderParam) -> c_int;
    mpv_render_context_free: fn(*mut MpvRenderContext);
}

impl Api {
    pub fn error_text(&self, code: c_int) -> String {
        // SAFETY: mpv_error_string returns a static string for any code.
        unsafe { CStr::from_ptr((self.mpv_error_string)(code)).to_string_lossy().into_owned() }
    }
}
