//! Windows specifics: keeping the screen on, noticing unplugged headphones, and handing a stream to
//! another program.

use std::path::{Path, PathBuf};

use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
use windows::Win32::Media::Audio::{DEVICE_STATE_ACTIVE, IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// Where the program keeps its files. Everything is under the program's folder when that can be
/// written to, so the whole thing can be carried on a USB stick.
pub struct Paths {
    pub program: PathBuf,
    pub data: PathBuf,
}

impl Paths {
    pub fn find() -> Self {
        let program =
            std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_owned)).unwrap_or_else(|| ".".into());
        let portable = program.join("data");
        let writable = std::fs::create_dir_all(&portable)
            .and_then(|()| {
                let probe = portable.join(".write-test");
                std::fs::write(&probe, b"")?;
                std::fs::remove_file(probe)
            })
            .is_ok();
        let data = match std::env::var_os("LOCALAPPDATA") {
            Some(local) if !writable => PathBuf::from(local).join("StreamPlay"),
            _ => portable,
        };
        Self { program, data }
    }

    pub fn settings(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    pub fn stream_cache(&self) -> PathBuf {
        self.data.join("stream_cache")
    }

    pub fn webview_data(&self) -> PathBuf {
        self.data.join("webview")
    }

    pub fn libmpv(&self) -> PathBuf {
        let beside = self.program.join("libmpv-2.dll");
        // A development build finds the copy that tools\fetch-libmpv.ps1 downloads.
        let vendored = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vendor/mpv/libmpv-2.dll");
        if cfg!(debug_assertions) && !beside.exists() && vendored.exists() { vendored } else { beside }
    }
}

/// libmpv links to the Vulkan loader, which arrives with graphics drivers and not with Windows.
/// Where the system has none, this loads the copy in `folder` first, and libmpv then binds to it.
/// The copy is not put beside the program, so that a system's own loader is always preferred.
pub fn load_vulkan_fallback(folder: &Path) {
    const NAME: &str = "vulkan-1.dll";
    // SAFETY: loading the Vulkan loader runs only its own initialisation.
    let installed = unsafe { Library::load_with_flags(NAME, LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if installed.is_err()
        // SAFETY: as above.
        && let Ok(library) = unsafe { Library::new(folder.join(NAME)) }
    {
        // It has to stay loaded until libmpv is.
        std::mem::forget(library);
    }
}

/// For failures before there is a window to show them in.
pub fn error_box(message: &str) {
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe { MessageBoxW(None, &HSTRING::from(message), w!("StreamPlay"), MB_OK | MB_ICONERROR) };
}

/// Keeps the screen and the PC awake while a video plays. Call from one thread only.
pub fn keep_awake(on: bool) {
    let flags = if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS };
    // SAFETY: sets the calling thread's power requirements; no pointers involved.
    unsafe { SetThreadExecutionState(flags) };
}

/// Spots the default sound output disappearing, as when headphones are unplugged.
#[derive(Default)]
pub struct AudioDeviceWatch {
    enumerator: Option<IMMDeviceEnumerator>,
    device: Option<HSTRING>,
}

impl AudioDeviceWatch {
    /// True once when the output that was in use has gone. Plugging something in does not count.
    pub fn device_was_removed(&mut self) -> bool {
        if self.enumerator.is_none() {
            // SAFETY: COM is initialised on the UI thread by the window library.
            self.enumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok();
        }
        let Some(enumerator) = &self.enumerator else { return false };
        // SAFETY: the returned id is copied and then freed with the COM allocator, as documented.
        unsafe {
            let current = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok().and_then(|device| {
                let id: PWSTR = device.GetId().ok()?;
                let owned = id.to_hstring();
                CoTaskMemFree(Some(id.0.cast()));
                Some(owned)
            });
            let removed = match (&self.device, &current) {
                (Some(before), now) if now.as_ref() != Some(before) => {
                    enumerator.GetDevice(PCWSTR(before.as_ptr())).and_then(|d| d.GetState()).ok()
                        != Some(DEVICE_STATE_ACTIVE)
                }
                _ => false,
            };
            self.device = current;
            removed
        }
    }
}

/// Opens a file or address with whatever Windows has registered for it.
pub fn shell_open(target: &str, arguments: Option<&str>) -> bool {
    let target = HSTRING::from(target);
    let arguments = arguments.map(HSTRING::from);
    let arguments = arguments.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr()));
    // SAFETY: NUL-terminated strings that live across the call.
    let result = unsafe { ShellExecuteW(None, w!("open"), &target, arguments, None, SW_SHOWNORMAL) };
    // Values above 32 mean success.
    result.0 as usize > 32
}

pub fn find_vlc() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|root| PathBuf::from(root).join("VideoLAN").join("VLC").join("vlc.exe"))
        .find(|path| path.is_file())
}

/// Hands the address to the default player through a one-line playlist, since opening an `http`
/// address directly would open a web browser.
pub fn open_in_default_player(data: &Path, url: &str) -> bool {
    let playlist = data.join("external.m3u");
    std::fs::write(&playlist, format!("#EXTM3U\n{url}\n")).is_ok() && shell_open(&playlist.to_string_lossy(), None)
}
