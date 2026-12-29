[CmdletBinding()]
param([switch]$Fetch, [switch]$Release, [switch]$Mapped)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent $PSScriptRoot
# The project may sit in a very long directory. MSVC's linker cannot read
# standard library paths over its path limit even when the files exist.
# A temporary unused alias plus explicit Rust sysroot fixes both paths.
if(!$Mapped -and $root.Length -gt 65) {
  $resolved=(Resolve-Path -LiteralPath $root).Path
  $choice=@('R','Q','S','T','U') | Where-Object { !(Get-PSDrive $_ -ErrorAction SilentlyContinue) } | Select-Object -First 1
  if(!$choice){throw 'No unused drive letter for temporary short-path build.'}
  $letter=$choice+':'
  & subst.exe $letter $resolved
  if($LASTEXITCODE){throw 'Could not create temporary build path.'}
  $returned=1
  try{
    $mappedRoot=$letter+'\'
    Set-Location -LiteralPath $mappedRoot
    $opts=@{Mapped=$true;Fetch=$Fetch;Release=$Release}
    & (Join-Path $mappedRoot 'windows-app\Build-Windows-Msvc.ps1') @opts
    $returned=$LASTEXITCODE
  }finally{
    Set-Location -LiteralPath $resolved
    $ours=(& subst.exe) | Where-Object {$_ -match ('^'+[regex]::Escape($letter)) -and $_ -like "*$resolved*"}
    if($ours){& subst.exe $letter /D|Out-Null}
  }
  exit $returned
}
$env:CARGO_HOME=Join-Path $root '.tools\cargo'
$env:RUSTUP_HOME=Join-Path $root '.tools\rustup'
$env:CARGO_TARGET_DIR=Join-Path $root '.tools\w'
$env:Path="$(Join-Path $env:CARGO_HOME 'bin');$env:Path"
$rustup=Join-Path $env:CARGO_HOME 'bin\rustup.exe'
$cargo=Join-Path $env:CARGO_HOME 'bin\cargo.exe'
$toolchain='1.101.0-x86_64-pc-windows-msvc'
$installed = & $rustup toolchain list
if(!($installed | Where-Object {$_ -like "$toolchain*"})){
    if(!$Fetch) { throw 'Project-local MSVC Rust toolchain is missing. Run this script with -Fetch.' }
    & $rustup toolchain install $toolchain --profile minimal
    if($LASTEXITCODE){exit $LASTEXITCODE}
}
$vswhere=Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if(!(Test-Path -LiteralPath $vswhere)){throw 'The Microsoft Build Tools installer is not present.'}
$vs=& $vswhere -latest -products Microsoft.VisualStudio.Product.BuildTools -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 Microsoft.VisualStudio.Component.Windows11SDK.26100 -property installationPath
if(!$vs){throw 'The required x64/x86 compiler and Windows SDK have not completed installation.'}
$vars=Join-Path ($vs | Select-Object -First 1) 'VC\Auxiliary\Build\vcvars64.bat'
if(!(Test-Path -LiteralPath $vars)){throw 'The MSVC developer environment launcher is missing.'}
# Import only the trusted official developer command prompt's process env. No global PATH changes.
$cmd='call "' + $vars + '" >nul && set'
$defined=& cmd.exe /d /s /c $cmd
if($LASTEXITCODE){throw 'Could not prepare the x64 MSVC environment.'}
foreach($row in $defined){
  if($row -match '^([^=]+)=(.*)$'){[Environment]::SetEnvironmentVariable($Matches[1],$Matches[2],'Process')}
}
# Restore our local Rust and target roots after the VS developer command environment.
$env:Path="$(Join-Path $env:CARGO_HOME 'bin');$env:Path"
$manifest=Join-Path $PSScriptRoot 'Cargo.toml'
if($Fetch){& $cargo "+$toolchain" fetch --manifest-path $manifest --target x86_64-pc-windows-msvc; if($LASTEXITCODE){exit $LASTEXITCODE}}
$sysroot=Join-Path $env:RUSTUP_HOME ('toolchains\'+$toolchain)
# Explicit sysroot prevents rustc from canonicalizing back to the long drive path.
# Native host==target; omit --target so the flag also applies to proc macros/build scripts.
$env:CARGO_ENCODED_RUSTFLAGS="--sysroot=$sysroot"
$buildArgs=@("+$toolchain",'build','--manifest-path',$manifest,'--locked','--offline','-j','3')
if($Release){$buildArgs+='--release'}
& $cargo @buildArgs
exit $LASTEXITCODE