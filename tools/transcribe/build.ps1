# Builds the local speech engine (transcribe-cli) with one CPU module for each processor level. At run time the
# program loads the module that fits the processor, so one installer works on new and old computers.
# Needs Git, Visual Studio 2022 Build Tools (C++) and CMake. package.ps1 takes the result from <WorkDir>\bdl.
# Keep -WorkDir short: longer paths can exceed the Windows path limit during the build.
# -Repository takes a URL or a local checkout of transcribe.cpp.
param(
    [string]$WorkDir = 'C:\bv',
    [string]$Repository = 'https://github.com/handy-computer/transcribe.cpp'
)
$ErrorActionPreference = 'Stop'
# transcribe.cpp 0.6.0 (tag v0.6.0). Another version also needs BUILT_IN_VERSION in engine\src\speech.rs
# (package.ps1 refuses a difference) and, when the authors change them, the texts in tools\transcribe\licenses.
$commit = 'fcdf11ce393741db1bf7a84c9d3b6d74c6684866'
$source = Join-Path $WorkDir 'src-dl'
$build = Join-Path $WorkDir 'bdl'
$patch = Join-Path $PSScriptRoot 'load-backends.patch'

$cmake = (Get-Command cmake.exe -ErrorAction SilentlyContinue | Select-Object -First 1).Source
if (-not $cmake) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $vswhere) {
        $cmake = & $vswhere -latest -products * -find 'Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe' | Select-Object -First 1
    }
}
if (-not $cmake) { throw 'cmake.exe was not found. Install the CMake part of Visual Studio Build Tools.' }

# Both folders are made again each time, so an old file cannot reach the installer.
foreach ($folder in $source, $build) {
    if (Test-Path -LiteralPath $folder) { Remove-Item -LiteralPath $folder -Recurse -Force }
}
New-Item -ItemType Directory -Path $WorkDir -Force | Out-Null

git clone --quiet $Repository $source
if ($LASTEXITCODE -ne 0) { throw "The source could not be copied from $Repository." }
git -C $source checkout --quiet $commit
if ($LASTEXITCODE -ne 0) { throw "Commit $commit is not in $Repository." }
git -C $source apply --ignore-whitespace $patch
if ($LASTEXITCODE -ne 0) { throw 'load-backends.patch does not apply.' }

# The installer ships the copies in tools\transcribe\licenses; a newer source must not leave an old text there.
$licences = @{
    'LICENSE'                             = 'LICENSE.txt'
    'ggml\LICENSE'                        = 'ggml.txt'
    'src\third_party\miniz\LICENSE'       = 'miniz.txt'
    'src\third_party\silero_vad\LICENSE'  = 'silero_vad.txt'
}
foreach ($name in $licences.Keys) {
    $theirs = (Get-Content -LiteralPath (Join-Path $source $name) -Raw) -replace "`r", ''
    $ours = (Get-Content -LiteralPath (Join-Path $PSScriptRoot "licenses\$($licences[$name])") -Raw) -replace "`r", ''
    if ($theirs -cne $ours) { throw "tools\transcribe\licenses\$($licences[$name]) differs from $name of the source." }
}

# The version of this source, as its own header states it.
$header = Get-Content -LiteralPath (Join-Path $source 'include\transcribe.h') -Raw
$version = @(foreach ($part in 'MAJOR', 'MINOR', 'PATCH') {
        if ($header -notmatch "#define\s+TRANSCRIBE_VERSION_$part\s+(\d+)") { throw 'The version is not in include\transcribe.h.' }
        $Matches[1]
    }) -join '.'

& $cmake -S $source -B $build -G 'Visual Studio 17 2022' -A x64 `
    -DTRANSCRIBE_BUILD_SHARED=ON -DTRANSCRIBE_GGML_BACKEND_DL=ON -DGGML_CPU_ALL_VARIANTS=ON `
    -DTRANSCRIBE_X86_CONSERVATIVE=ON -DTRANSCRIBE_VULKAN=OFF -DTRANSCRIBE_BUILD_TESTS=OFF
if ($LASTEXITCODE -ne 0) { throw 'CMake configure failed.' }
& $cmake --build $build --config Release --parallel
if ($LASTEXITCODE -ne 0) { throw 'The speech engine build failed.' }
# package.ps1 compares this with the version that distill-engine.exe expects.
Set-Content -LiteralPath (Join-Path $build 'bin\Release\transcribe-version.txt') -Value $version -Encoding ascii

Write-Host ("Speech engine {0} ready: {1}" -f $version, (Join-Path $build 'bin\Release\transcribe-cli.exe'))
