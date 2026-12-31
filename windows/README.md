# StreamPlay for Windows

The Android app, rebuilt in Rust as a portable Windows program. It plays video straight from HTTP(S)
download endpoints without downloading the file first.

## Run

Unzip the portable package and run `StreamPlay.exe`. Nothing is installed.

- Needs 64-bit Windows 10 or 11 and a graphics driver with OpenGL.
- Web Catcher also needs the WebView2 runtime, which Windows 11 already has.
- Settings, recent streams, the Web Catcher's browser profile and temporary stream buffers are kept in
  `data\` beside the program. If that folder cannot be written to, `%LOCALAPPDATA%\StreamPlay` is used.
- Recent streams keep their request headers and cookies in `data\settings.json` as plain text, as the
  Android app keeps them. Clear the history before handing the folder to someone else.

To open something, paste a link, pick a file, drop a file on the window, or pass it on the command
line: `StreamPlay.exe "https://example.com/download?id=1"`.

## Build

Needs Rust (MSVC toolchain) and the Visual Studio C++ build tools.

```powershell
cd windows
powershell -ExecutionPolicy Bypass -File tools\fetch-libmpv.ps1   # once: libmpv and the Vulkan loader
cargo run                                                          # debug build
cargo test
powershell -ExecutionPolicy Bypass -File tools\package.ps1         # portable zip in dist\
```

| Folder | Contents |
| --- | --- |
| `core` | The streaming engine: probing, container sniffing, block and ring caches, local HTTP bridge, settings store. No GUI, fully testable. |
| `app` | The window, the player (libmpv), Web Catcher (WebView2). |
| `tools` | Library download, packaging, icon generation. |

## Keyboard and mouse

| Key | Action | Key | Action |
| --- | --- | --- | --- |
| Space, K | Play / pause | A | Audio tracks |
| Left, Right | Back / forward 10 s | S | Subtitles |
| Up, Down | Volume | V | Subtitle appearance |
| M | Mute | Z | Aspect ratio |
| F, F11 | Full screen | I | Stream information |
| P | Mini player | L | Lock controls |
| R | Rotate the video | Esc | Close dialog, leave full screen or mini player, go back |
| [ , ] | Slower / faster | Backspace | Go back |

On the video: click shows or hides the controls; double-click on the left or right side skips 10 s, in
the middle toggles full screen; drag sideways to seek; drag up or down on the left for brightness, on
the right for volume; the wheel changes the volume.

## Differences from the Android app

| Android | Windows |
| --- | --- |
| ExoPlayer with FFmpeg and libass | libmpv (FFmpeg and libass) |
| Picture-in-Picture | A small always-on-top window |
| Screen rotation | Rotates the video |
| Brightness gesture changes the screen backlight | Changes the brightness of the video |
| Share and "Open with" | Command line, drag and drop, paste |
| Open in an external player | VLC if installed, the default video player, or copy the local address |

The horizontal subtitle position applies to text subtitles. Picture subtitles (PGS, VobSub) and ASS
drawn with its original styling keep their own horizontal placement.

## Libraries that are downloaded, not committed

`tools\fetch-libmpv.ps1` downloads both and checks each against its publisher's SHA-256 digest. The
package ships them with their licences.

- **libmpv** (`libmpv-2.dll`), the LGPL build from
  [zhongfly/mpv-winbuild](https://github.com/zhongfly/mpv-winbuild). It is loaded at run time, so it can
  be replaced with another build.
- **Vulkan loader** (`fallback\vulkan-1.dll`), from LunarG's official runtime. libmpv links to it, and it
  normally comes with the graphics driver rather than with Windows. The bundled copy is loaded only on a
  PC that has none.

The interface font, Plus Jakarta Sans, is committed in `app\assets\fonts` and built into the program. It
is under the SIL Open Font License, which the package includes.
