param(
    [string]$OutDir = '',
    [string]$YtDlp = '',
    [string]$Transcribe = '',
    [string]$Pdfium = '',
    [string]$VcRuntime = '',
    [switch]$SkipBuild,
    [switch]$SkipInstaller,
    [string]$Makensis = ''
)
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot

if (-not $OutDir) { $OutDir = Join-Path $PSScriptRoot 'dist\Distill' }
# CARGO_TARGET_DIR, when set, holds both builds (cargo puts every crate there).
$engineTarget = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'engine\target' }
$shellTarget = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'src-tauri\target' }
$engineExe = Join-Path $engineTarget 'release\distill-engine.exe'
$shellExe = Join-Path $shellTarget 'release\distill.exe'
$webDir = Join-Path $PSScriptRoot 'ui'

function Resolve-Tool([string]$override, [string]$envName, [string[]]$candidates, [string]$name) {
    if ($override) {
        if (-not (Test-Path -LiteralPath $override)) { throw "$name was not found at $override" }
        return (Resolve-Path -LiteralPath $override).Path
    }
    $fromEnv = [Environment]::GetEnvironmentVariable($envName)
    if ($fromEnv -and (Test-Path -LiteralPath $fromEnv)) { return (Resolve-Path -LiteralPath $fromEnv).Path }
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) { return (Resolve-Path -LiteralPath $candidate).Path }
    }
    $onPath = Get-Command $name -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($onPath) { return $onPath.Source }
    return $null
}

if (-not $SkipBuild) {
    Write-Host 'Building engine'
    cargo build --release --manifest-path engine\Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw 'Engine build failed.' }
    Write-Host 'Building app shell'
    cargo build --release --manifest-path src-tauri\Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw 'App build failed.' }
}
foreach ($required in @($engineExe, $shellExe)) {
    if (-not (Test-Path -LiteralPath $required)) { throw "Missing build output: $required" }
}
if (-not (Test-Path -LiteralPath (Join-Path $webDir 'index.html'))) { throw "Missing UI files: $webDir" }

$transcribeExe = Resolve-Tool $Transcribe 'DISTILL_TRANSCRIBE' @('C:\bv\bdl\bin\Release\transcribe-cli.exe') 'transcribe-cli.exe'
if (-not $transcribeExe) { throw 'transcribe-cli.exe was not found. Run tools\transcribe\build.ps1, pass -Transcribe or set DISTILL_TRANSCRIBE.' }
# The speech engine loads its libraries from its own folder, one CPU module for each processor level
# (tools\transcribe\build.ps1). All of them go into the installer; a missing one would break some computers only.
$transcribeLibraries = @('transcribe.dll', 'ggml.dll', 'ggml-base.dll') +
    @('x64', 'sse42', 'sandybridge', 'haswell', 'skylakex', 'cannonlake', 'cascadelake', 'icelake', 'alderlake' | ForEach-Object { "ggml-cpu-$_.dll" })
$transcribeDir = Split-Path -Parent $transcribeExe
foreach ($library in $transcribeLibraries) {
    if (-not (Test-Path -LiteralPath (Join-Path $transcribeDir $library))) { throw "$library is not next to $transcribeExe. Build the speech engine with tools\transcribe\build.ps1." }
}
# build.ps1 writes the version of what it built. It must be the version that distill-engine.exe calls the built-in one,
# or a downloaded engine would be compared with the wrong number (checked below, on the staged engine).
$versionFile = Join-Path $transcribeDir 'transcribe-version.txt'
if (-not (Test-Path -LiteralPath $versionFile)) { throw "$versionFile is missing. Build the speech engine with tools\transcribe\build.ps1." }
$speechVersion = (Get-Content -LiteralPath $versionFile -Raw).Trim()
$speechLicences = Join-Path $PSScriptRoot 'tools\transcribe\licenses'
if (-not (Test-Path -LiteralPath (Join-Path $speechLicences 'LICENSE.txt'))) { throw "Missing licence texts of the speech engine: $speechLicences" }

# The Visual C++ runtime. Not every computer has it, and the app does not start without it, so Microsoft's
# redistributable files go beside the programs that load them. The newest copy of the installed Visual Studio is used.
$runtimeFiles = @('msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll')
if (-not $VcRuntime) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $vswhere) {
        $VcRuntime = & $vswhere -products * -property installationPath |
            ForEach-Object { Get-ChildItem -Path (Join-Path $_ 'VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT\vcruntime140.dll') -ErrorAction SilentlyContinue } |
            Sort-Object { $_.VersionInfo.FileVersionRaw } | Select-Object -Last 1 | ForEach-Object { $_.DirectoryName }
    }
}
if (-not $VcRuntime) { throw 'The Visual C++ redistributable files were not found. Install the C++ build tools of Visual Studio, or pass -VcRuntime with their folder.' }
foreach ($file in $runtimeFiles) {
    $path = Join-Path $VcRuntime $file
    if (-not (Test-Path -LiteralPath $path)) { throw "$file is not in $VcRuntime." }
    $signature = Get-AuthenticodeSignature -LiteralPath $path
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') { throw "$path has no valid signature of Microsoft." }
}

$ytdlpExe = Resolve-Tool $YtDlp 'DISTILL_YTDLP' @() 'yt-dlp.exe'
if (-not $ytdlpExe) {
    $ytdlpExe = Join-Path $PSScriptRoot 'tools\yt-dlp.exe'
    New-Item -ItemType Directory -Path (Split-Path $ytdlpExe) -Force | Out-Null
    Write-Host 'Downloading yt-dlp'
    Invoke-WebRequest -Uri 'https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe' -OutFile $ytdlpExe
}
& $ytdlpExe --version | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'yt-dlp does not run. Download it again.' }

# PDF reader (change local-sources-r2): pdfium.dll goes next to distill-engine.exe, which binds to it at run time.
# The release is pinned in tools\pdfium\pinned.json; a file with another SHA-256 is refused. Nothing is downloaded here.
$pdfiumPin = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'tools\pdfium\pinned.json') -Raw | ConvertFrom-Json
$pdfiumDll = Resolve-Tool $Pdfium 'DISTILL_PDFIUM' @((Join-Path $PSScriptRoot 'tools\pdfium\pdfium.dll')) 'pdfium.dll'
if (-not $pdfiumDll) { throw "pdfium.dll was not found. Pass -Pdfium, set DISTILL_PDFIUM, or put it in tools\pdfium\ (release $($pdfiumPin.release), see tools\pdfium\pinned.json)." }
$pdfiumHash = (Get-FileHash -LiteralPath $pdfiumDll -Algorithm SHA256).Hash
if ($pdfiumHash -ne $pdfiumPin.library.sha256) { throw "pdfium.dll at $pdfiumDll has SHA-256 $pdfiumHash; the pinned release $($pdfiumPin.release) has $($pdfiumPin.library.sha256)." }
foreach ($licence in @('tools\pdfium\LICENSE', 'tools\pdfium\licenses')) {
    if (-not (Test-Path -LiteralPath (Join-Path $PSScriptRoot $licence))) { throw "Missing licence text of PDFium: $licence" }
}

if (Test-Path -LiteralPath $OutDir) { Remove-Item -LiteralPath $OutDir -Recurse -Force }
New-Item -ItemType Directory -Path $OutDir, (Join-Path $OutDir 'tools') | Out-Null
Copy-Item -LiteralPath $shellExe -Destination (Join-Path $OutDir 'Distill.exe')
Copy-Item -LiteralPath $engineExe -Destination (Join-Path $OutDir 'distill-engine.exe')
Copy-Item -LiteralPath $pdfiumDll -Destination (Join-Path $OutDir 'pdfium.dll')
$licenceDir = Join-Path $OutDir 'pdfium-licenses'
New-Item -ItemType Directory -Path $licenceDir | Out-Null
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'tools\pdfium\LICENSE') -Destination (Join-Path $licenceDir 'LICENSE.txt')
Copy-Item -Path (Join-Path $PSScriptRoot 'tools\pdfium\licenses\*') -Destination $licenceDir
$speechLicenceDir = Join-Path $OutDir 'transcribe-licenses'
New-Item -ItemType Directory -Path $speechLicenceDir | Out-Null
Copy-Item -Path (Join-Path $speechLicences '*') -Destination $speechLicenceDir
Copy-Item -LiteralPath $webDir -Destination (Join-Path $OutDir 'ui') -Recurse
Copy-Item -LiteralPath $ytdlpExe -Destination (Join-Path $OutDir 'tools\yt-dlp.exe')
Copy-Item -LiteralPath $transcribeExe -Destination (Join-Path $OutDir 'tools\transcribe-cli.exe')
foreach ($library in $transcribeLibraries) {
    Copy-Item -LiteralPath (Join-Path $transcribeDir $library) -Destination (Join-Path $OutDir "tools\$library")
}
Copy-Item -LiteralPath (Join-Path $VcRuntime 'vcruntime140.dll') -Destination $OutDir
foreach ($file in $runtimeFiles) { Copy-Item -LiteralPath (Join-Path $VcRuntime $file) -Destination (Join-Path $OutDir 'tools') }
# The staged speech engine must load a CPU module from the staged folder.
$devices = (& (Join-Path $OutDir 'tools\transcribe-cli.exe') --list-devices -q) -join "`n"
if ($LASTEXITCODE -ne 0 -or $devices -notmatch 'kind=cpu') { throw 'The staged speech engine did not load a CPU module.' }

# Smoke test: the staged engine must start, serve the staged UI, and stop on stdin close.
$probe = Join-Path $env:TEMP ('distill-package-' + [guid]::NewGuid().ToString('N'))
$env:DISTILL_CONFIG_DIR = $probe
$env:DISTILL_DATA_DIR = $probe
try {
    # An engine without this switch starts its server instead; the closed standard input ends it again.
    $expected = (($null | & (Join-Path $OutDir 'distill-engine.exe') --speech-version --exit-on-stdin-close) -join "`n").Trim()
    if ($expected -ne $speechVersion) { throw "The speech engine is $speechVersion; distill-engine.exe expects '$expected'. Change tools\transcribe\build.ps1 or BUILT_IN_VERSION in engine\src\speech.rs." }

    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = Join-Path $OutDir 'distill-engine.exe'
    $info.Arguments = '--ui "' + (Join-Path $OutDir 'ui') + '" --exit-on-stdin-close'
    $info.UseShellExecute = $false
    $info.RedirectStandardInput = $true
    $info.RedirectStandardOutput = $true
    $info.CreateNoWindow = $true
    $process = [System.Diagnostics.Process]::Start($info)
    $ready = $false
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
        $line = $process.StandardOutput.ReadLine()
        if ($null -eq $line) { break }
        if ($line -like 'READY *') { $ready = $true; break }
    }
    if (-not $ready) { $process.Kill(); throw 'Staged engine did not start.' }
    if (-not (Test-Path -LiteralPath (Join-Path $probe 'library.sqlite3'))) {
        $process.Kill()
        throw 'Staged engine did not create a fresh library.'
    }
    $process.StandardInput.Close()
    if (-not $process.WaitForExit(10000)) { $process.Kill(); throw 'Staged engine did not stop when stdin closed.' }
    Write-Host "Engine smoke test passed (port line READY)."
} finally {
    Remove-Item Env:DISTILL_CONFIG_DIR -ErrorAction SilentlyContinue
    Remove-Item Env:DISTILL_DATA_DIR -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $probe -Recurse -Force -ErrorAction SilentlyContinue
}

$size = (Get-ChildItem -LiteralPath $OutDir -Recurse -File | Measure-Object Length -Sum).Sum / 1MB
Write-Host ("Packaged to {0} ({1:N1} MB). Run Distill.exe." -f $OutDir, $size)

if (-not $SkipInstaller) {
    $config = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json
    $version = [string]$config.version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Bad version in tauri.conf.json: $version" }
    if (-not $Makensis) {
        $Makensis = Join-Path $env:LOCALAPPDATA 'tauri\NSIS\Bin\makensis.exe'
        if (-not (Test-Path -LiteralPath $Makensis)) { $Makensis = (Get-Command makensis.exe -ErrorAction SilentlyContinue | Select-Object -First 1).Source }
    }
    if (-not $Makensis -or -not (Test-Path -LiteralPath $Makensis)) { throw 'makensis.exe was not found. Pass -Makensis.' }
    $setup = Join-Path (Split-Path -Parent $OutDir) ("Distill-Setup-$version.exe")
    if (Test-Path -LiteralPath $setup) { Remove-Item -LiteralPath $setup -Force }
    Write-Host "Building installer $setup"
    & $Makensis /V2 "/DVERSION=$version" "/DSTAGE=$OutDir" "/DOUTFILE=$setup" (Join-Path $PSScriptRoot 'installer\distill.nsi')
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $setup)) { throw 'Installer build failed.' }
    Write-Host ("Installer ready: {0} ({1:N1} MB)" -f $setup, ((Get-Item -LiteralPath $setup).Length / 1MB))
}
