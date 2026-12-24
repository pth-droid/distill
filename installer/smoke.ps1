# Installed-app smoke test. Installs the setup exe silently into a temp folder,
# runs the installed engine and shell with Python hidden from PATH, then
# uninstalls and checks that program files are gone and the library stays.
# Usage: powershell -File installer\smoke.ps1 [-Setup dist\Distill-Setup-<release>-<build>.exe]
param([string]$Setup = '')
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path -Parent $PSScriptRoot
if (-not $Setup) {
    $Setup = (Get-ChildItem -LiteralPath (Join-Path $root 'dist') -Filter 'Distill-Setup-*.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName
}
if (-not $Setup -or -not (Test-Path -LiteralPath $Setup)) { throw 'Setup exe not found. Run package.ps1 first.' }
$Setup = (Resolve-Path -LiteralPath $Setup).Path

$uninstKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Distill'
$shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Distill.lnk'
if ((Test-Path $uninstKey) -or (Test-Path -LiteralPath $shortcut)) {
    throw 'A Distill install already exists for this user (uninstall key or Start menu shortcut). The smoke test will not overwrite it.'
}

$work = Join-Path $env:TEMP ('distill-smoke-' + [guid]::NewGuid().ToString('N'))
$installDir = Join-Path $work 'app'
$library = Join-Path $work 'library'
$webview = Join-Path $work 'webview2'
New-Item -ItemType Directory -Path $work, $library, $webview | Out-Null
$started = New-Object System.Collections.Generic.List[System.Diagnostics.Process]
$results = New-Object System.Collections.Generic.List[string]
$failed = $false
$installStarted = $false

function Check([bool]$ok, [string]$what) {
    $state = if ($ok) { 'PASS' } else { 'FAIL' }
    $line = "$state  $what"
    Write-Host $line
    $script:results.Add($line)
    if (-not $ok) { $script:failed = $true }
}

# PATH with every Python folder removed.
$origEntries = @($env:PATH -split ';' | Where-Object { $_ })
$cleanEntries = @($origEntries | Where-Object {
    $_ -notmatch 'python' -and
    -not (Test-Path -LiteralPath (Join-Path $_ 'python.exe')) -and
    -not (Test-Path -LiteralPath (Join-Path $_ 'py.exe')) -and
    -not (Test-Path -LiteralPath (Join-Path $_ 'python3.exe'))
})
$cleanPath = $cleanEntries -join ';'
Write-Host "PATH entries: $($origEntries.Count) -> $($cleanEntries.Count) ($($origEntries.Count - $cleanEntries.Count) Python folders removed)"

function New-Start([string]$file, [string]$arguments, [bool]$redirect) {
    $info = New-Object System.Diagnostics.ProcessStartInfo
    $info.FileName = $file
    $info.Arguments = $arguments
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardInput = $redirect
    $info.RedirectStandardOutput = $redirect
    $info.EnvironmentVariables['PATH'] = $cleanPath
    $info.EnvironmentVariables['DISTILL_DATA_DIR'] = $library
    $info.EnvironmentVariables['DISTILL_CONFIG_DIR'] = $library
    $info.EnvironmentVariables['WEBVIEW2_USER_DATA_FOLDER'] = $webview
    foreach ($name in 'DISTILL_ENGINE', 'DISTILL_UI') { $info.EnvironmentVariables.Remove($name) }
    $process = [System.Diagnostics.Process]::Start($info)
    $script:started.Add($process)
    return $process
}

function Get-EngineChildren([int]$parentId) {
    @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$parentId" | Where-Object { $_.Name -eq 'distill-engine.exe' })
}

try {
    # 1. Silent install.
    $installStarted = $true
    $install = Start-Process -FilePath $Setup -ArgumentList '/S', "/D=$installDir" -Wait -PassThru
    Check ($install.ExitCode -eq 0) "silent install exit code 0 (got $($install.ExitCode))"
    foreach ($file in 'Distill.exe', 'distill-engine.exe', 'pdfium.dll', 'pdfium-licenses\LICENSE.txt', 'pdfium-licenses\pdfium.txt', 'ui\index.html', 'tools\yt-dlp.exe', 'tools\transcribe-cli.exe', 'tools\transcribe.dll', 'tools\ggml.dll', 'tools\ggml-base.dll', 'tools\ggml-cpu-x64.dll', 'tools\ggml-cpu-haswell.dll', 'vcruntime140.dll', 'tools\msvcp140.dll', 'tools\vcruntime140.dll', 'tools\vcruntime140_1.dll', 'transcribe-licenses\LICENSE.txt', 'transcribe-licenses\ggml.txt', 'transcribe-licenses\miniz.txt', 'transcribe-licenses\silero_vad.txt', 'Uninstall.exe') {
        Check (Test-Path -LiteralPath (Join-Path $installDir $file)) "installed file $file"
    }
    # The installed engine finds its PDF reader library next to itself (change local-sources-r2): for a file that is not
    # there it answers 'unreadable'; without pdfium.dll it would answer 'reader_missing'.
    $pdfAnswer = (& (Join-Path $installDir 'distill-engine.exe') --pdf-text (Join-Path $work 'no-such-file.pdf')) -join ''
    Check ($pdfAnswer -match '"status":"unreadable"') "installed PDF reader finds pdfium.dll (answer: $pdfAnswer)"
    # The installed speech engine loads a CPU module from its own folder.
    $devices = (& (Join-Path $installDir 'tools\transcribe-cli.exe') --list-devices -q) -join ' '
    Check ($devices -match 'kind=cpu') "installed speech engine loads a CPU module (answer: $devices)"
    Check (Test-Path -LiteralPath $shortcut) 'Start menu shortcut created'
    Check (Test-Path $uninstKey) 'HKCU uninstall key created'
    if (Test-Path $uninstKey) {
        $reg = Get-ItemProperty $uninstKey
        Check ($reg.InstallLocation -eq $installDir) 'uninstall key InstallLocation is the install folder'
    }
    if ($failed) { throw 'install step failed' }

    # 2. Installed engine, Python hidden.
    $savedPath = $env:PATH
    $env:PATH = $cleanPath
    $pythonVisible = $null -ne (Get-Command python.exe, py.exe, python3.exe -ErrorAction SilentlyContinue)
    $env:PATH = $savedPath
    Check (-not $pythonVisible) 'python is not resolvable on the test PATH'
    $engine = New-Start (Join-Path $installDir 'distill-engine.exe') ('--ui "' + (Join-Path $installDir 'ui') + '" --exit-on-stdin-close') $true
    $port = $null
    $readTask = $engine.StandardOutput.ReadLineAsync()
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
        if (-not $readTask.Wait(1000)) { continue }
        $line = $readTask.Result
        if ($null -eq $line) { break }
        if ($line -match '^READY (\d+)') { $port = [int]$Matches[1]; break }
        $readTask = $engine.StandardOutput.ReadLineAsync()
    }
    Check ($null -ne $port) "installed engine printed READY (port $port)"
    if ($port) {
        # A computer without the Visual C++ runtime needs the copy of the installer, so that one must be in use.
        $runtime = @($engine.Modules | Where-Object { $_.ModuleName -eq 'vcruntime140.dll' } | ForEach-Object { $_.FileName })
        Check ($runtime.Count -eq 1 -and $runtime[0] -eq (Join-Path $installDir 'vcruntime140.dll')) "engine loads the Visual C++ runtime of the install folder (got $runtime)"
        $page = Invoke-WebRequest -UseBasicParsing -Uri "http://127.0.0.1:$port/" -TimeoutSec 10
        Check ($page.StatusCode -eq 200) "GET / status $($page.StatusCode)"
        Check ($page.Content -match 'Distill') 'GET / HTML contains the app (Distill)'
        $health = Invoke-WebRequest -UseBasicParsing -Uri "http://127.0.0.1:$port/api/health" -TimeoutSec 10
        Check ($health.StatusCode -eq 200) "GET /api/health status $($health.StatusCode) body: $($health.Content)"
        Check (Test-Path -LiteralPath (Join-Path $library 'library.sqlite3')) 'engine created its library in the temp data folder'
    }
    $engine.StandardInput.Close()
    Check ($engine.WaitForExit(10000)) 'engine exits after stdin close'

    # 3. Installed shell: starts, spawns engine, closes gracefully.
    $shell = New-Start (Join-Path $installDir 'Distill.exe') '' $false
    $child = @()
    $deadline = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $deadline -and $child.Count -eq 0) {
        Start-Sleep -Milliseconds 500
        $child = @(Get-EngineChildren $shell.Id)
    }
    Check ($child.Count -ge 1) 'Distill.exe started a distill-engine.exe child'
    if ($child.Count -ge 1) {
        Check ($child[0].ExecutablePath -eq (Join-Path $installDir 'distill-engine.exe')) 'child engine runs from the install folder'
    }
    Start-Sleep -Seconds 10
    $shell.Refresh()
    Check (-not $shell.HasExited) 'Distill.exe still running after 10 s'
    $hadWindow = $false
    for ($i = 0; $i -lt 20; $i++) { $shell.Refresh(); if ($shell.MainWindowHandle -ne 0) { $hadWindow = $true; break }; Start-Sleep -Milliseconds 500 }
    Check $hadWindow 'Distill.exe has a main window'
    $null = $shell.CloseMainWindow()
    Check ($shell.WaitForExit(15000)) 'Distill.exe exits after CloseMainWindow'
    Start-Sleep -Seconds 1
    $left = @()
    foreach ($c in $child) { if (Get-Process -Id $c.ProcessId -ErrorAction SilentlyContinue) { $left += $c } }
    Check ($left.Count -eq 0) 'no engine process survives after Distill.exe closes'
} catch {
    Write-Host "ERROR  $($_.Exception.Message)"
    $failed = $true
} finally {
    foreach ($p in $started) { try { if (-not $p.HasExited) { $p.Kill() } } catch {} }
    Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -like "*$webview*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}

# 4. Uninstall (silent; the uninstaller runs from a temp copy, so poll until the folder is gone).
try {
    if (Test-Path -LiteralPath (Join-Path $installDir 'Uninstall.exe')) {
        Start-Sleep -Seconds 2
        Start-Process -FilePath (Join-Path $installDir 'Uninstall.exe') -ArgumentList '/S' -Wait | Out-Null
        $deadline = (Get-Date).AddSeconds(30)
        while ((Get-Date) -lt $deadline -and (Test-Path -LiteralPath $installDir)) { Start-Sleep -Milliseconds 500 }
    }
    if ($installStarted) {
        Check (-not (Test-Path -LiteralPath $installDir)) 'uninstall removed the program folder'
        Check (-not (Test-Path -LiteralPath $shortcut)) 'uninstall removed the Start menu shortcut'
        Check (-not (Test-Path $uninstKey)) 'uninstall removed the HKCU uninstall key'
        Check (Test-Path -LiteralPath (Join-Path $library 'library.sqlite3')) 'library folder and database survive uninstall'
    }
} finally {
    # Remove anything this run created that the uninstaller left behind.
    if (Test-Path $uninstKey) {
        if ((Get-ItemProperty $uninstKey).InstallLocation -eq $installDir) { Remove-Item $uninstKey -Recurse -Force }
    }
    if (Test-Path -LiteralPath $shortcut) {
        $target = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
        if ($target -eq (Join-Path $installDir 'Distill.exe')) { Remove-Item -LiteralPath $shortcut -Force }
    }
    Start-Sleep -Seconds 1
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}
$fails = @($results | Where-Object { $_ -like 'FAIL*' }).Count
Write-Host "SMOKE RESULT: $($results.Count - $fails) passed, $fails failed"
if ($fails -gt 0 -or $failed) { exit 1 }
