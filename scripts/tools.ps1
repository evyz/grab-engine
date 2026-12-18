# Downloads yt-dlp and FFmpeg into .tools/bin and checks them against GitHub's SHA-256.
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
$cache = New-Item -Force -ItemType Directory .tools
$bin = New-Item -Force -ItemType Directory .tools/bin
function Get-ReleaseFile($repo, $name) {
    $headers = @{}
    if ($env:GITHUB_TOKEN) { $headers.Authorization = "Bearer $env:GITHUB_TOKEN" }
    $release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest" -Headers $headers
    $asset = $release.assets | Where-Object name -eq $name
    if ($asset.digest -notmatch '^sha256:([a-f0-9]{64})$') { throw "No SHA256 for $name" }
    $hash = $Matches[1]
    $file = Join-Path $cache $name
    if (!(Test-Path $file) -or (Get-FileHash $file).Hash -ne $hash) {
        curl.exe -fLsS --retry 3 -o $file $asset.browser_download_url
        if ($LASTEXITCODE -or (Get-FileHash $file).Hash -ne $hash) { throw "Failed verification: $name" }
    }
    return $file
}
Copy-Item (Get-ReleaseFile yt-dlp/yt-dlp yt-dlp.exe) $bin -Force
Expand-Archive (Get-ReleaseFile BtbN/FFmpeg-Builds ffmpeg-master-latest-win64-gpl.zip) "$cache/ff" -Force
foreach ($name in 'ffmpeg.exe', 'ffprobe.exe') { Copy-Item "$cache/ff/*/bin/$name" $bin -Force }
"Tools are in $bin"
