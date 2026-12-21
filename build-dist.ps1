$ErrorActionPreference = 'Stop'

Push-Location -LiteralPath $PSScriptRoot
try {
    cargo build --release --locked --bin wot-battle-analyzer
    if ($LASTEXITCODE -ne 0) {
        throw "Cargo-Build fehlgeschlagen (Exitcode $LASTEXITCODE)."
    }

    $dist = Join-Path $PSScriptRoot 'dist'
    New-Item -ItemType Directory -Path $dist -Force | Out-Null
    $binary = Join-Path $dist 'WoT-Battle-Analyzer.exe'
    Copy-Item -LiteralPath 'target/release/wot-battle-analyzer.exe' -Destination $binary
    Write-Output $binary
} finally {
    Pop-Location
}
