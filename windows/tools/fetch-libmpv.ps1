# Downloads the two libraries that are not built from this repository:
#
#   vendor\mpv     the LGPL build of libmpv, the player engine, from the newest release of
#                  https://github.com/zhongfly/mpv-winbuild
#   vendor\vulkan  the Vulkan loader libmpv links to, from LunarG's official runtime. Graphics
#                  drivers normally install it, so it is only a fallback.
#
# Each download is checked against the SHA-256 digest its publisher gives for it.
#
#   powershell -ExecutionPolicy Bypass -File tools\fetch-libmpv.ps1 [-Force]
param([switch]$Force)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$root = Split-Path -Parent $PSScriptRoot
$vendor = Join-Path $root 'vendor'
$downloads = Join-Path $vendor 'download'
$headers = @{ 'User-Agent' = 'libmpv-fetch' }
# Windows' own tar (libarchive) reads both 7z and zip files.
$tar = "$env:SystemRoot\System32\tar.exe"
New-Item -ItemType Directory -Force $downloads | Out-Null

function Get-Verified($url, $name, $sha256) {
    $file = Join-Path $downloads $name
    if (-not (Test-Path $file)) {
        Write-Host "Downloading $name..."
        Invoke-WebRequest -Headers $headers -Uri $url -OutFile $file -UseBasicParsing
    }
    $actual = (Get-FileHash -Algorithm SHA256 $file).Hash.ToLowerInvariant()
    if ($actual -ne $sha256) {
        Remove-Item $file -Force
        throw "$name does not match its digest. Expected $sha256, got $actual."
    }
    return $file
}

function New-EmptyFolder($path) {
    if (Test-Path $path) { Remove-Item $path -Recurse -Force }
    New-Item -ItemType Directory -Force $path | Out-Null
}

# libmpv
$mpv = Join-Path $vendor 'mpv'
$licence = Join-Path $mpv 'LICENSE.LGPL.txt'
if (-not $Force -and (Test-Path (Join-Path $mpv 'libmpv-2.dll')) -and (Test-Path $licence)) {
    "libmpv is already in $mpv (use -Force to fetch it again)."
} else {
    $release = Invoke-RestMethod -Headers $headers -Uri 'https://api.github.com/repos/zhongfly/mpv-winbuild/releases/latest'
    # The plain x86_64 build, not x86_64-v3, so that it runs on older processors too.
    $asset = $release.assets |
        Where-Object { $_.name -match '^mpv-dev-lgpl-x86_64-\d{8}-git-[0-9a-f]+\.7z$' } |
        Select-Object -First 1
    if (-not $asset) { throw "Release $($release.tag_name) has no LGPL x86_64 development archive." }
    if ($asset.digest -notmatch '^sha256:([0-9a-f]{64})$') { throw "GitHub gives no SHA-256 digest for $($asset.name)." }
    $sha = $Matches[1]
    $archive = Get-Verified $asset.browser_download_url $asset.name $sha

    New-EmptyFolder $mpv
    & $tar -xf $archive -C $mpv
    if ($LASTEXITCODE -ne 0) { throw "Could not extract $archive." }
    Invoke-WebRequest -Headers $headers -UseBasicParsing -OutFile $licence `
        -Uri 'https://raw.githubusercontent.com/mpv-player/mpv/master/LICENSE.LGPL'
    Set-Content -Encoding utf8 (Join-Path $mpv 'SOURCE.txt') @"
libmpv-2.dll comes from $($asset.name)
(release $($release.tag_name) of https://github.com/zhongfly/mpv-winbuild).
SHA-256 of that archive: $sha
"@
    "libmpv is ready in $mpv."
}

# Vulkan loader
$vulkan = Join-Path $vendor 'vulkan'
if (-not $Force -and (Test-Path (Join-Path $vulkan 'vulkan-1.dll'))) {
    "The Vulkan loader is already in $vulkan."
} else {
    $version = (Invoke-RestMethod -Headers $headers -Uri 'https://vulkan.lunarg.com/sdk/latest/windows.txt').Trim()
    $list = Invoke-RestMethod -Headers $headers -Uri 'https://vulkan.lunarg.com/sdk/files.json'
    $entry = $list.windows.$version.files |
        Where-Object { $_.file_name -match '^VulkanRT-X64-[\d.]+-Components\.zip$' } |
        Select-Object -First 1
    if (-not $entry -or $entry.sha -notmatch '^[0-9a-f]{64}$') { throw "LunarG lists no runtime zip for Vulkan $version." }
    $archive = Get-Verified "https://sdk.lunarg.com/sdk/download/$version/windows/$($entry.file_name)" $entry.file_name $entry.sha

    New-EmptyFolder $vulkan
    $inside = $entry.file_name -replace '\.zip$', ''
    & $tar -xf $archive -C $vulkan --strip-components=1 "$inside/VulkanRT-License.txt"
    if ($LASTEXITCODE -ne 0) { throw "Could not extract the licence from $archive." }
    & $tar -xf $archive -C $vulkan --strip-components=2 "$inside/x64/vulkan-1.dll"
    if ($LASTEXITCODE -ne 0) { throw "Could not extract the loader from $archive." }
    "The Vulkan loader $version is ready in $vulkan."
}
