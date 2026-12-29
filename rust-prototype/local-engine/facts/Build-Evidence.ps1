param([switch]$Test)
$ErrorActionPreference='Stop'
$base=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$local=Join-Path $base '.tools'
if(Test-Path (Join-Path $local 'cargo/bin/cargo.exe')){
    $env:CARGO_HOME=Join-Path $local 'cargo';$env:RUSTUP_HOME=Join-Path $local 'rustup'
    $env:Path="$(Join-Path $env:CARGO_HOME 'bin');$env:Path"
}
$helper=Join-Path $local 'host-helpers'
if(Test-Path $helper){ $env:Path="$helper;$env:Path" }
$env:CARGO_TARGET_DIR=Join-Path $local 'reader-evidence-target'
$manifest=Join-Path $PSScriptRoot 'Cargo.toml'
& cargo build --offline --locked --release --manifest-path $manifest
if($LASTEXITCODE){ exit $LASTEXITCODE }
if($Test){ & cargo test --offline --locked --manifest-path $manifest; exit $LASTEXITCODE }
