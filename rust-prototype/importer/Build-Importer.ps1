[CmdletBinding()]
param([switch] $Fetch, [switch] $Test)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$env:CARGO_HOME = Join-Path $root '.tools\cargo'
$env:RUSTUP_HOME = Join-Path $root '.tools\rustup'
$env:CARGO_TARGET_DIR = Join-Path $root 'target'
$env:Path = "$(Join-Path $root '.tools\host-helpers');$(Join-Path $env:CARGO_HOME 'bin');$env:Path"
$cargo = Join-Path $env:CARGO_HOME 'bin\cargo.exe'
if (!(Test-Path -LiteralPath $cargo)) { $cargo = (Get-Command cargo).Source }
$manifest = Join-Path $PSScriptRoot 'Cargo.toml'
if ($Fetch) { & $cargo fetch --manifest-path $manifest; if($LASTEXITCODE){exit $LASTEXITCODE} }
if ($Test) { & $cargo test --manifest-path $manifest --locked --offline; if($LASTEXITCODE){exit $LASTEXITCODE} }
& $cargo build --manifest-path $manifest --release --locked --offline
exit $LASTEXITCODE