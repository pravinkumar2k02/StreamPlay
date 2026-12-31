# Builds the release program and puts the portable package in windows\dist.
#
#   powershell -ExecutionPolicy Bypass -File tools\package.ps1
$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { $env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path" }

& (Join-Path $PSScriptRoot 'fetch-libmpv.ps1')

# Cargo reads .cargo\config.toml (static C runtime) from the folder it is run in.
Push-Location $root
try {
    cargo build --release
    if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
} finally {
    Pop-Location
}

$version = [regex]::Match((Get-Content (Join-Path $root 'Cargo.toml') -Raw), '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
if (-not $version) { throw 'No version in Cargo.toml.' }

$dist = Join-Path $root 'dist'
$folder = Join-Path $dist 'StreamPlay'
$zip = Join-Path $dist "StreamPlay-$version-windows-x64-portable.zip"

# Only the program files are replaced: a data folder left from trying the package out stays.
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item (Join-Path $root 'target\release\StreamPlay.exe') $folder -Force
Copy-Item (Join-Path $root 'vendor\mpv\libmpv-2.dll') $folder -Force
Copy-Item (Join-Path $root 'vendor\mpv\LICENSE.LGPL.txt') (Join-Path $folder 'libmpv-LICENSE.LGPL.txt') -Force
Copy-Item (Join-Path $root 'vendor\mpv\SOURCE.txt') (Join-Path $folder 'libmpv-SOURCE.txt') -Force
# The licence of the font built into the program.
Copy-Item (Join-Path $root 'app\assets\fonts\OFL.txt') (Join-Path $folder 'PlusJakartaSans-OFL.txt') -Force
# In a folder of its own, so that the loader a graphics driver installed is used when there is one.
$fallback = Join-Path $folder 'fallback'
New-Item -ItemType Directory -Force $fallback | Out-Null
Copy-Item (Join-Path $root 'vendor\vulkan\vulkan-1.dll') $fallback -Force
Copy-Item (Join-Path $root 'vendor\vulkan\VulkanRT-License.txt') $fallback -Force
Set-Content -Encoding utf8 (Join-Path $folder 'README.txt') @"
StreamPlay $version for Windows (portable)

Unzip this folder anywhere, a USB stick included, and run StreamPlay.exe. Nothing is installed.
Settings, recent streams and temporary buffers are kept in the "data" folder beside the program.
Recent streams keep their request headers and cookies there as plain text.

Needs 64-bit Windows 10 or 11 and a graphics driver with OpenGL.
Web Catcher also needs the WebView2 runtime, which Windows 11 already has.

Video playback is done by libmpv (mpv and FFmpeg), used under the LGPL and loaded from
libmpv-2.dll, which you may replace with another build. See libmpv-LICENSE.LGPL.txt and
libmpv-SOURCE.txt.

The interface font is Plus Jakarta Sans, under the SIL Open Font License
(PlusJakartaSans-OFL.txt).

fallback\vulkan-1.dll is the Khronos Vulkan loader, used only on a PC whose graphics driver did
not install one. See fallback\VulkanRT-License.txt.

https://github.com/pravinkumar2k02/StreamPlay
"@

if (Test-Path $zip) { Remove-Item $zip -Force }
$files = 'StreamPlay.exe', 'libmpv-2.dll', 'libmpv-LICENSE.LGPL.txt', 'libmpv-SOURCE.txt', 'PlusJakartaSans-OFL.txt', 'README.txt', 'fallback'
# The files are named one by one so that a data folder is never put into the zip.
Compress-Archive -Path ($files | ForEach-Object { Join-Path $folder $_ }) -DestinationPath $zip

"Package: $zip"
"Folder:  $folder"
