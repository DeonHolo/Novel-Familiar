[CmdletBinding()]
param([Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$repo=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$source=Join-Path $repo 'rust-prototype'
$tools=(Resolve-Path (Join-Path $source '.tools')).Path
$Destination=[IO.Path]::GetFullPath($Destination)
if (![IO.Path]::GetDirectoryName($Destination).Equals($tools,[StringComparison]::OrdinalIgnoreCase) -or
    [IO.Path]::GetFileName($Destination) -notmatch '^public-build-[a-zA-Z0-9-]+$') {
  throw 'Use a fresh public-build-* child of the project-local ignored .tools directory.'
}
if (Test-Path -LiteralPath $Destination) { throw 'Public staging must start in a fresh directory.' }
# Public allowlist. Review any new asset/modules explicitly instead of copying the
# development checkout (which can contain compiled private novel text).
$files=@('Cargo.toml','Cargo.lock','build.rs','Build-Reader.ps1','index.html','boot.js','styles.css',
  'src/main.rs','src/appearance.rs','src/domain.rs','src/state.rs','src/live.rs','src/library.rs','src/reader.rs','src/companion.rs',
  'assets/books/cartographer-rain.svg','assets/books/lantern-register.svg','assets/books/orchard-clock.svg'
)
$hashes=[ordered]@{}
function ReadHash([string]$relative,[string]$base) {
  $item=Get-Item -LiteralPath (Join-Path $base $relative)
  if ($item.PSIsContainer -or ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
    throw 'Unexpected public-source file type.'
  }
  return (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash
}
foreach ($f in $files) {$hashes[$f]=ReadHash $f $source}
$null=New-Item -ItemType Directory -Path $Destination
foreach ($f in $files) {
  $to=Join-Path $Destination $f
  $null=New-Item -ItemType Directory -Force -Path (Split-Path -Parent $to)
  Copy-Item -LiteralPath (Join-Path $source $f) -Destination $to
}
foreach ($f in $files) {
  if ((ReadHash $f $source) -ne $hashes[$f] -or (ReadHash $f $Destination) -ne $hashes[$f]) {
    throw 'Source changed while staging. Discard this staging directory; rebuild from a new reviewed snapshot.'
  }
}
$meta=[ordered]@{kind='public-source-snapshot';files=$hashes}
[IO.File]::WriteAllText((Join-Path $Destination 'SOURCE-SNAPSHOT.json'),($meta|ConvertTo-Json -Depth 4),[Text.UTF8Encoding]::new($false))
Write-Output ('Prepared isolated public source: '+$Destination)
Write-Output 'No build run. The clean snapshot contains no private fixture, original novel assets, model, data or compiled private WASM.'
