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

# One release number for the window, the engine and the installer (change app-version). The installer takes its
# number from tauri.conf.json; the two Cargo manifests must carry the same one, or Settings would show another
# number than the installer's name. To release, raise the number in all three files.
function Get-ManifestVersion([string]$path) {
    $package = ((Get-Content -LiteralPath $path -Raw) -split '\[package\]', 2)[1]
    if ($package -and ($package -split "`n\[", 2)[0] -match '(?m)^\s*version\s*=\s*"([^"]+)"') { return $Matches[1] }
    throw "No version in the [package] table of $path."
}
$version = [string](Get-Content -LiteralPath (Join-Path $PSScriptRoot 'src-tauri\tauri.conf.json') -Raw | ConvertFrom-Json).version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw "Bad version in src-tauri\tauri.conf.json: $version" }
foreach ($manifest in @('engine\Cargo.toml', 'src-tauri\Cargo.toml')) {
    $found = Get-ManifestVersion (Join-Path $PSScriptRoot $manifest)
    if ($found -ne $version) { throw "$manifest has version $found; src-tauri\tauri.conf.json has $version. Use one number in engine\Cargo.toml, src-tauri\Cargo.toml and src-tauri\tauri.conf.json." }
}

if (-not $SkipBuild) {
    # The build mark that Settings shows: the commit of this checkout, with "-changed" when a tracked file differs
    # from that commit. The engine's build script reads both values (engine\build.rs).
    $commit = 'unknown'
    if (Get-Command git -ErrorAction SilentlyContinue) {
        $head = & git rev-parse --short=7 HEAD
        if ($LASTEXITCODE -eq 0 -and $head) {
            $commit = ([string]$head).Trim()
            if (& git status --porcelain --untracked-files=no) { $commit += '-changed' }
        }
    }
    $env:DISTILL_BUILD = $commit
    $env:DISTILL_BUILT = (Get-Date).ToString('yyyy-MM-dd')
    try {
        Write-Host "Building engine $version (build $commit)"
        cargo build --release --manifest-path engine\Cargo.toml
        if ($LASTEXITCODE -ne 0) { throw 'Engine build failed.' }
        Write-Host 'Building app shell'
        cargo build --release --manifest-path src-tauri\Cargo.toml
        if ($LASTEXITCODE -ne 0) { throw 'App build failed.' }
    } finally {
        Remove-Item Env:DISTILL_BUILD, Env:DISTILL_BUILT -ErrorAction SilentlyContinue
    }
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

    # The staged programs must be the release that the installer will be named after (they can be older with
    # -SkipBuild). The engine answers "<release> <build mark> <build day>"; the build mark goes into the name of the
    # installer, so two installers of one release never share a name.
    $about = @(((($null | & (Join-Path $OutDir 'distill-engine.exe') --version --exit-on-stdin-close) -join ' ').Trim()) -split '\s+')
    # An engine from before release 0.2.0 does not know the switch: it starts its server and prints its port line.
    $staged = if ($about[0] -match '^\d+\.\d+\.\d+$') { "release $($about[0])" } else { 'older than release 0.2.0 (it does not answer --version)' }
    if ($about[0] -ne $version) { throw "The staged distill-engine.exe is $staged; src-tauri\tauri.conf.json has $version. Build again without -SkipBuild." }
    $build = if ($about.Count -gt 1 -and $about[1] -match '^[0-9A-Za-z.+-]{1,40}$') { $about[1] } else { 'dev' }
    $windowVersion = (Get-Item -LiteralPath (Join-Path $OutDir 'Distill.exe')).VersionInfo.ProductVersion
    if ($windowVersion -ne $version) { throw "The staged Distill.exe is release '$windowVersion'; src-tauri\tauri.conf.json has $version. Build again without -SkipBuild." }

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
Write-Host ("Packaged Distill {0} (build {1}) to {2} ({3:N1} MB). Run Distill.exe." -f $version, $build, $OutDir, $size)

if (-not $SkipInstaller) {
    if (-not $Makensis) {
        $Makensis = Join-Path $env:LOCALAPPDATA 'tauri\NSIS\Bin\makensis.exe'
        if (-not (Test-Path -LiteralPath $Makensis)) { $Makensis = (Get-Command makensis.exe -ErrorAction SilentlyContinue | Select-Object -First 1).Source }
    }
    if (-not $Makensis -or -not (Test-Path -LiteralPath $Makensis)) { throw 'makensis.exe was not found. Pass -Makensis.' }
    $setup = Join-Path (Split-Path -Parent $OutDir) ("Distill-Setup-$version-$build.exe")
    if (Test-Path -LiteralPath $setup) { Remove-Item -LiteralPath $setup -Force }
    Write-Host "Building installer $setup"
    & $Makensis /V2 "/DVERSION=$version" "/DSTAGE=$OutDir" "/DOUTFILE=$setup" (Join-Path $PSScriptRoot 'installer\distill.nsi')
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $setup)) { throw 'Installer build failed.' }
    Write-Host ("Installer ready: {0} ({1:N1} MB)" -f $setup, ((Get-Item -LiteralPath $setup).Length / 1MB))
}
