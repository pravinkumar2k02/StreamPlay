# StreamPlay — Android Download-Endpoint Video Streamer

**StreamPlay** is a standalone Android application that streams **MKV**, **MP4**, **WebM**, **MOV**, **AVI**, **FLV**, **MPEG-TS**, **HLS**, and **DASH** videos directly from HTTP/HTTPS download endpoints **without downloading the video to device storage**, with VLC-parity player controls.

A portable **Windows** version, written in Rust, is in [`windows/`](windows/README.md). The Android APK and
the Windows zip are on the [releases page](https://github.com/pravinkumar2k02/StreamPlay/releases).

## Why It Works When VLC Fails on a Download Endpoint

Many download endpoints break standard media players like VLC because they:
- Return `Content-Disposition: attachment` and `Content-Type: application/octet-stream` with no file extension in the URL
- Reject `HEAD` requests (`403`/`405`) on signed download URLs
- Redirect across hosts while requiring session cookies, `Referer`, `Authorization`, or a browser `User-Agent`
- Ignore or reject HTTP `Range` requests (always returning `HTTP 200 OK` from byte `0` instead of `206 Partial Content`)

StreamPlay's `DownloadEndpointSession` + `SmartExtractorsFactory` solves all four:
1. **No `HEAD` requests**: Probes safely with an HTTP `GET` (`Range: bytes=0-65535`), automatically falling back to plain `GET` if the server rejects `Range` (`400`/`416`/`501`).
2. **Magic-byte container sniffing (`ContainerSniffer`)**: Identifies MKV, WebM, MP4, MOV, AVI, FLV, MPEG-TS, HLS, DASH, or HTML login pages from header bytes regardless of `Content-Type` or missing file extensions.
3. **Range-capable endpoints (`HTTP 206`)**: Uses a bounded ephemeral LRU block cache (`BoundedBlockCacheFile`, max 128 MB in `cacheDir`, pinning header & tail `moov`/`Cues`) so seeking and `-10s` / `+10s` skips stay fast and storage stays clean.
4. **Non-Range endpoints (`HTTP 200 OK`)**: Pumps the single live `200 OK` stream into a bounded header-pinned circular ring file (`PinnedRingCacheFile` in `cacheDir`, auto-deleted on exit), disables MKV `Cues` seek-to-EOF so playback begins immediately from byte `0`, and builds a real-time `MkvClusterIndex` so `-10s` / `+10s` skips work cleanly inside buffered content. The download waits while it would overwrite anything not played yet, and a dropped connection is picked up again.

## VLC-Style Player Features

- **Play / Pause** (tap toggle, center control, audio focus & headset-unplug auto-pause)
- **Skip ±10 Seconds** (dedicated `-10s` / `+10s` buttons, double-tap left/right screen halves with cumulative counter, and horizontal swipe scrubbing)
- **Subtitles** (embedded MKV/MP4 SRT, ASS/SSA via `libass` or customizable text cues, PGS, VobSub, WebVTT, Off toggle, external `.srt` / `.ass` / `.vtt` file picker, plus persisted **Subtitle Appearance & Position** settings: transparent or adjustable background opacity, subtitle size `60%–200%`, vertical/horizontal placement presets & sliders, and interactive **Move / Drag on Video** with pinch-to-resize)
- **Audio Track Selection** (switch embedded multi-language / surround audio tracks + Auto / FFmpeg / Hardware decoder selector via NextLib FFmpeg decoders)
- **Aspect Ratio** (`Best fit`, `Fit screen (crop)`, `Fill / stretch`, `16:9`, `4:3`, `21:9`, `18:9`, `1:1`)
- **Additional Controls**: Left/right vertical swipe for brightness & volume, playback speed (`0.5x`–`2.0x`), screen lock, landscape/portrait rotate, Picture-in-Picture (PiP), and live Stream Diagnostics + local HTTP bridge for external players.
- **Web Catcher & Share Integration**: Built-in WebView download interceptor (`WebCatcherScreen`) captures clicked download buttons along with active cookies/User-Agent/Referer and streams them instead of downloading; also accepts shared links (`ACTION_SEND`) and video URLs (`ACTION_VIEW`).

## Build & Run Tests

```powershell
cd StreamPlay
.\gradlew.bat testDebugUnitTest assembleDebug
```

Built APK is copied to `StreamPlay/StreamPlay.apk`.

## License

Copyright (C) 2026 pravinkumar. Licensed under the [GNU General Public License v3.0](LICENSE), because the Android app builds on [NextLib](https://github.com/anilbeesetti/nextlib), which is GPL-3.0. Bundled fonts and libraries keep their own licenses.
