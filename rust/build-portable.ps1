param([string]$OutputDirectory = "")
$ErrorActionPreference = "Stop"
$projectRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $PSScriptRoot ("artifacts\prototype-" + (Get-Date -Format "yyyyMMdd-HHmmss")) }
if (Test-Path -LiteralPath $OutputDirectory) { throw "Output directory already exists: $OutputDirectory" }
Push-Location $projectRoot
try {
    cargo build --locked --release --manifest-path rust/engine/Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw "Engine build failed" }
    cargo build --locked --release --manifest-path rust/src-tauri/Cargo.toml
    if ($LASTEXITCODE -ne 0) { throw "Desktop build failed" }
    New-Item -ItemType Directory -Path $OutputDirectory | Out-Null
    Copy-Item -LiteralPath rust/engine/target/release/distill-engine.exe -Destination $OutputDirectory
    Copy-Item -LiteralPath rust/src-tauri/target/release/distill.exe -Destination $OutputDirectory
    Copy-Item -LiteralPath rust/ui -Destination (Join-Path $OutputDirectory "ui") -Recurse
    Set-Content -LiteralPath (Join-Path $OutputDirectory "README.txt") -Encoding utf8 -Value "Distill Rust prototype: read-only library viewer. Windows with WebView2 required. Not a replacement for the Python application."
    Write-Output "Built read-only prototype: $OutputDirectory"
} finally { Pop-Location }
