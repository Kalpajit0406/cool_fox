# Fetches NVIDIA Streamline 2.14.16 (DLSS Super Resolution) from the GitHub
# release zip into a local SDK dir outside the repo, verified before use.
# Nothing here is committed: the DLLs are NVIDIA's, under the Streamline
# license, and the repo's .gitignore already ignores *.dll. Headers are
# fetched with the zip, not vendored.
#
#   powershell -ExecutionPolicy Bypass -File scripts\get-streamline-sdk.ps1
#
# The release zip's SHA-256 is NOT published on NVIDIA's docs pages, so no
# pin can be baked in here. The script REFUSES to proceed until
# $ExpectedSha256 below is filled with the hash you verified yourself:
# download the 2.14.16 release zip once from
# https://github.com/NVIDIA-RTX/Streamline/releases/tag/v2.14.16, run
#   Get-FileHash <zip> -Algorithm SHA256
# and paste the hash. Do not invent one, and do not paste a hash from a
# third-party page. After the pin is filled, every run re-verifies the
# download against it, and every DLL must also carry a valid Authenticode
# signature (Get-AuthenticodeSignature) before it is copied anywhere.
# WinVerifyTrust plus sl::security::verifyEmbeddedSignature are the
# runtime-side checks (Programming Guide 2.14.16, section 2.1.1); this
# script is the fetch-time half, not a substitute for them.
#
# Layout note: the release zip is the GitHub release asset, not the
# auto-generated "Source code" archive (which has no binaries). The asset
# name is resolved through the GitHub Releases API instead of being
# hard-coded, so a renamed asset fails loudly with the asset list instead
# of silently fetching the wrong file.
param(
    [string]$Version = '2.14.16',
    [string]$OutDir = '',
    [string]$GitHubToken = '',
    [switch]$Force
)
$ErrorActionPreference = 'Stop'

# Default install dir follows $Version so -Version X lands in an X dir.
if (-not $PSBoundParameters.ContainsKey('OutDir') -or [string]::IsNullOrWhiteSpace($OutDir)) {
    $OutDir = Join-Path $env:LOCALAPPDATA "cool_fox\streamline-sdk\$Version"
}

# --- SHA-256 PIN (REQUIRED) -------------------------------------------------
# Fill this in after verifying the release zip yourself (see the header).
# The script refuses to download anything while this is empty or still a
# placeholder. Record the filled value in docs/dlss.md as well.
$ExpectedSha256 = ''

if ([string]::IsNullOrWhiteSpace($ExpectedSha256) -or $ExpectedSha256 -match 'TODO|PLACEHOLDER' -or $ExpectedSha256 -match '^0{64}$') {
    Write-Error @"
No SHA-256 pin for the Streamline $Version release zip. Refusing to fetch.

To fill it in (once):
  1. Download the $Version release zip from
     https://github.com/NVIDIA-RTX/Streamline/releases/tag/v$Version
     (the release asset, NOT the auto-generated "Source code" archive).
  2. Run: Get-FileHash <zip> -Algorithm SHA256
  3. Paste the hash into `$ExpectedSha256 in scripts\get-streamline-sdk.ps1
     and record it in docs/dlss.md.
"@
}

$work = Join-Path ([IO.Path]::GetTempPath()) "cool_fox-streamline-$Version"
New-Item -ItemType Directory -Force $work | Out-Null
$package = Join-Path $work 'streamline.zip'

$headers = @{ 'User-Agent' = 'cool_fox-streamline-fetcher' }
if ($GitHubToken) { $headers['Authorization'] = "Bearer $GitHubToken" }
$release = Invoke-RestMethod -Uri "https://api.github.com/repos/NVIDIA-RTX/Streamline/releases/tags/v$Version" -Headers $headers
$zips = @($release.assets | Where-Object { $_.name -like '*.zip' })
if ($zips.Count -ne 1) {
    Write-Error @"
Expected exactly one .zip release asset for Streamline $Version, found $($zips.Count):
$($release.assets.name -join "`n")
Refusing to guess which asset is the SDK. Pick it on the releases page and pin it.
"@
}
$assetName = $zips[0].name
$url = $zips[0].browser_download_url

if (-not (Test-Path $package) -or $Force) {
    Write-Host "Downloading Streamline $Version ($assetName) from github.com"
    Invoke-WebRequest -Uri $url -OutFile $package -UseBasicParsing -Headers $headers
}

$hash = (Get-FileHash -Path $package -Algorithm SHA256).Hash
if ($hash -ne $ExpectedSha256.ToUpperInvariant()) {
    Remove-Item -Force $package
    Write-Error "SHA-256 mismatch for the Streamline $Version zip: got $hash, expected $ExpectedSha256. Deleted the download."
}

$unpacked = Join-Path $work 'unpacked'
if ((Test-Path $unpacked) -and $Force) { Remove-Item -Recurse -Force $unpacked }
if (-not (Test-Path $unpacked)) {
    Expand-Archive -Path $package -DestinationPath $unpacked -Force
}

# DLSS SR only: the interposer, the common plugin, the DLSS feature plugin,
# the NGX model DLL, and the headers the wiring needs. No frame-generation
# DLLs are fetched (DLSS FG is RTX 40+ only; the Dell's RTX 3050 cannot
# use it).
$wantedDlls = 'sl.interposer.dll', 'sl.common.dll', 'sl.dlss.dll', 'nvngx_dlss.dll'
$wantedHeaders = 'sl.h', 'sl_consts.h', 'sl_dlss.h'
$found = @{}
foreach ($name in ($wantedDlls + $wantedHeaders)) {
    $hit = Get-ChildItem -Path $unpacked -Recurse -File -Filter $name -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $hit) { Write-Error "Streamline $Version zip has no $name; refusing to install a partial SDK." }
    $found[$name] = $hit.FullName
}

# Authenticode before use (Programming Guide 2.1.1): every DLL must carry
# a valid NVIDIA signature. A DLL that fails here is never copied.
foreach ($dll in $wantedDlls) {
    $sig = Get-AuthenticodeSignature -FilePath $found[$dll]
    if ($sig.Status -ne 'Valid') {
        Write-Error "$dll signature is $($sig.Status) ($($sig.StatusMessage)); refusing to install."
    }
    Write-Host "$dll : Authenticode $($sig.Status) ($($sig.SignerCertificate.Subject))"
}

$binDir = Join-Path $OutDir 'bin\x64'
$includeDir = Join-Path $OutDir 'include'
New-Item -ItemType Directory -Force $binDir, $includeDir | Out-Null
foreach ($dll in $wantedDlls) { Copy-Item -Force $found[$dll] $binDir }
foreach ($header in $wantedHeaders) { Copy-Item -Force $found[$header] $includeDir }

@"
Streamline $Version
asset: $assetName
sha256: $hash
fetched: $(Get-Date -Format o)
bin: $binDir
include: $includeDir
signatures: all Valid at fetch time (re-check at load: WinVerifyTrust + verifyEmbeddedSignature)
"@ | Out-File -Encoding utf8 (Join-Path $OutDir 'streamline-sdk.receipt.txt')

Write-Host "Streamline $Version in $((Resolve-Path $OutDir).Path)"
Write-Host "Next: read docs/dlss.md for the slInit identity and the Dell gate before wiring anything."
