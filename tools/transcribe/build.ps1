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
$commit = 'adfc50210a3f026a655a3e19937d90ef2bf0728c'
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

& $cmake -S $source -B $build -G 'Visual Studio 17 2022' -A x64 `
    -DTRANSCRIBE_BUILD_SHARED=ON -DTRANSCRIBE_GGML_BACKEND_DL=ON -DGGML_CPU_ALL_VARIANTS=ON `
    -DTRANSCRIBE_X86_CONSERVATIVE=ON -DTRANSCRIBE_VULKAN=OFF -DTRANSCRIBE_BUILD_TESTS=OFF
if ($LASTEXITCODE -ne 0) { throw 'CMake configure failed.' }
& $cmake --build $build --config Release --parallel
if ($LASTEXITCODE -ne 0) { throw 'The speech engine build failed.' }

Write-Host ("Speech engine ready: {0}" -f (Join-Path $build 'bin\Release\transcribe-cli.exe'))
