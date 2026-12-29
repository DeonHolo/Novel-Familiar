[CmdletBinding()]
param([switch]$Fetch)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
$env:CARGO_HOME=Join-Path $root '.tools\cargo'
$env:RUSTUP_HOME=Join-Path $root '.tools\rustup'
$env:CARGO_TARGET_DIR=Join-Path $root '.tools\windows-shell-target'
$env:Path="$(Join-Path $root '.tools\host-helpers');$(Join-Path $env:CARGO_HOME 'bin');$env:Path"
$env:RC=Join-Path $root '.tools\llvm-mingw-20261215-ucrt-x86_64\bin\x86_64-w64-mingw32-windres.exe'
$cargo=Join-Path $env:CARGO_HOME 'bin\cargo.exe'
$manifest=Join-Path $PSScriptRoot 'Cargo.toml'
if ($Fetch) { & $cargo fetch --manifest-path $manifest --target x86_64-pc-windows-gnu; if($LASTEXITCODE){exit $LASTEXITCODE} }
& $cargo build --manifest-path $manifest --locked --offline --target x86_64-pc-windows-gnu -j 4
exit $LASTEXITCODE