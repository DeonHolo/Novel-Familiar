[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$OutputDirectory
)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$repo=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$root=Join-Path $repo 'rust-prototype'
if (Test-Path -LiteralPath (Join-Path $root 'private-review')) {
  throw 'Release builds must use a fresh checkout without the private-review fixture.'
}
foreach ($private in @('local-data','.qa-private','reader-exports','raw-corpus')) {
  if (Test-Path -LiteralPath (Join-Path $root $private)) { throw 'Release source includes private local data; build from a fresh checkout.' }
}
if (Test-Path -LiteralPath (Join-Path $root 'dist')) { throw 'Release source includes old dist; fresh checkout required.' }
$OutputDirectory=[IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Use a new release-artifact output directory.' }
$version=[regex]::Match([IO.File]::ReadAllText((Join-Path $root 'windows-app/Tauri.toml')),'(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"\s*$').Groups[1].Value
if (!$version) { throw 'Expected stable semver in Tauri.toml.' }
$cargoVersion=[regex]::Match([IO.File]::ReadAllText((Join-Path $root 'windows-app/Cargo.toml')),'(?m)^version\s*=\s*"([^"]+)"\s*$').Groups[1].Value
if ($version -ne $cargoVersion) { throw 'Tauri and Cargo application versions must match.' }
if($env:GITHUB_REF_TYPE -eq 'tag' -and $env:GITHUB_REF_NAME -ne ('reader-v'+$version)) { throw 'Release tag must match application version.' }

$job=Join-Path ([IO.Path]::GetTempPath()) ('reader-build-'+[guid]::NewGuid())
$payload=Join-Path $job 'payload'
$reader=Join-Path $payload 'reader'
$null=New-Item -ItemType Directory -Path $job,$payload,$reader,$OutputDirectory
function Fetch-Verified([string]$Url,[string]$File,[string]$Sha) {
  Invoke-WebRequest -Uri $Url -OutFile $File -MaximumRedirection 5
  if ((Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash -ne $Sha) { throw 'Downloaded dependency failed checksum verification.' }
}
function Unzip([string]$File,[string]$Destination) {
  [void][System.IO.Directory]::CreateDirectory($Destination)
  [System.IO.Compression.ZipFile]::ExtractToDirectory($File,$Destination)
}
function Copy-One([string]$Source,[string]$Destination) {
  $entry=Get-Item -LiteralPath $Source -ErrorAction Stop
  if ($entry.PSIsContainer -or ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Unexpected bundled file type.' }
  $null=New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Destination)
  Copy-Item -LiteralPath $Source -Destination $Destination
}
function Copy-PublicDist {
  $src=Join-Path $root 'dist'
  if (Test-Path -LiteralPath (Join-Path $src 'LOCAL-PRIVATE-REVIEW.txt')) { throw 'PRIVATE WASM build cannot be released.' }
  foreach($entry in (Get-ChildItem -LiteralPath $src -File -Recurse -Force)) {
    $relative=[IO.Path]::GetRelativePath($src,$entry.FullName).Replace('\','/')
    if ($relative -notmatch '^(?:index\.html|boot\.js|styles\.css|pkg/iggy_reader(?:_bg)?\.(?:js|wasm)|assets/books/[^/]+\.svg)$') {
      throw "Unreviewed frontend resource: $relative"
    }
    Copy-One $entry.FullName (Join-Path $reader ('dist/'+$relative))
  }
  foreach ($required in @('index.html','pkg/iggy_reader_bg.wasm','pkg/iggy_reader.js')) {
    if (!(Test-Path -LiteralPath (Join-Path $reader ('dist/'+$required)))) { throw 'Missing frontend asset.' }
  }
}

# Supported MSVC toolchain on GitHub's Windows runner, never use the development
# checkout's portable GNU compiler or private prebuilt WASM.
& rustup toolchain install 1.101.0 --profile minimal --target wasm32-unknown-unknown
$env:RUSTUP_TOOLCHAIN='1.101.0-x86_64-pc-windows-msvc'
$hostTarget='x86_64-pc-windows-msvc'
if ((& rustc -vV | Select-String '^host:').Line -ne ('host: '+$hostTarget)) { throw 'Expected MSVC host.' }
$bindgen=[regex]::Match([IO.File]::ReadAllText((Join-Path $root 'Cargo.lock')),'name = "wasm-bindgen"\r?\nversion = "([^"]+)"').Groups[1].Value
if (!$bindgen) { throw 'Cannot establish matching wasm-bindgen CLI.' }
$cliRoot=Join-Path $job 'cli'
& cargo install --locked wasm-bindgen-cli --version $bindgen --root $cliRoot
$env:Path=(Join-Path $cliRoot 'bin')+';'+$env:Path

& (Join-Path $PSScriptRoot 'Prepare-PortableRuntimes.ps1') -ReaderDirectory $reader -ScratchDirectory $job
$node=Join-Path $reader '.tools/node/node.exe'
$env:READER_PDF_PYTHON=Join-Path $reader '.tools/pdf-python/Scripts/python.exe'
# Test/compile all native crates, no real novels or local model.
Push-Location -LiteralPath $root
try {
  $env:CARGO_TARGET_DIR=Join-Path $root 'target'
  & cargo test --manifest-path importer/Cargo.toml --locked
  & cargo build --manifest-path importer/Cargo.toml --locked --release
  & $env:READER_PDF_PYTHON -I -B importer/test_cli.py
  Copy-One (Join-Path $env:CARGO_TARGET_DIR 'release/reader-import.exe') (Join-Path $reader 'target/release/reader-import.exe')
  $env:CARGO_TARGET_DIR=Join-Path $root '.tools/reader-evidence-target'
  & cargo test --manifest-path local-engine/facts/Cargo.toml --locked
  & cargo build --manifest-path local-engine/facts/Cargo.toml --locked --release
  Copy-One (Join-Path $env:CARGO_TARGET_DIR 'release/reader-evidence.exe') (Join-Path $reader '.tools/reader-evidence-target/release/reader-evidence.exe')
  $env:CARGO_TARGET_DIR=Join-Path $root 'target'
  & cargo test --locked --lib
  & cargo build --locked --release --lib --target wasm32-unknown-unknown
  & (Join-Path $root 'Build-Reader.ps1') -SkipCargo
  if ($LASTEXITCODE) { throw 'WASM packaging failed.' }
  Copy-PublicDist
  & $node --test local-engine/analysis.test.mjs qa/reader-api.test.mjs qa/note-cache.test.mjs qa/local-provider.test.mjs qa/watch-revisions.test.mjs qa/coverage-api.test.mjs qa/model-lease.test.mjs qa/packaged-assets.test.mjs
  & $node qa/fresh-library.mjs
  $env:CARGO_TARGET_DIR=Join-Path $root '.tools/windows-shell-target'
  & cargo build --manifest-path windows-app/Cargo.toml --target $hostTarget --release --locked
  Copy-One (Join-Path $env:CARGO_TARGET_DIR ($hostTarget+'/release/reading-room-windows.exe')) (Join-Path $payload 'reading-room-windows.exe')
} finally { Pop-Location }

# Explicit runtime allowlist: no private review/code fixture, test results,
# checkpoints, user books, .env/signing keys, logs, development toolchains or weights.
foreach($name in @('watch.mjs')) {
  Copy-One (Join-Path $root $name) (Join-Path $reader $name)
}
foreach($name in @('reader-api.mjs','analysis.mjs','note-cache.mjs','watch-identity.mjs','provider.mjs','Install-LocalModel.ps1','LOCAL-MODEL.md')) {
  Copy-One (Join-Path $root ('local-engine/'+$name)) (Join-Path $reader ('local-engine/'+$name))
}
[IO.File]::WriteAllText((Join-Path $payload 'VERSION.txt'),$version)
$readme=@'
Novel Familiar __VERSION__ (Windows x64)
Extract this ZIP into a new folder and run reading-room-windows.exe.
Requires Windows WebView2 and the compatible MSVC runtime. Node and the text-layer PDF helper are bundled.
No local books, models, reading data or keys are in this package. A model is optional.
To install it in the Windows user data folder, run from the extracted archive:
  .\reader\local-engine\Install-LocalModel.ps1 -InferenceDir (Join-Path $env:LOCALAPPDATA 'IggyReadingRoom\inference')
See reader/local-engine/LOCAL-MODEL.md for size and prerequisites.
Keep previous versions until the replacement works. Close the old application before changing versions.
This is a portable archive; automatic in-place executable replacement is not supported.
Do not copy your library into the installation folder.
'@
[IO.File]::WriteAllText((Join-Path $payload 'README.txt'),$readme.Replace('__VERSION__',$version))
$archive=Join-Path $OutputDirectory "NovelFamiliar-$version-windows-x64-portable.zip"
[System.IO.Compression.ZipFile]::CreateFromDirectory($payload,$archive,[System.IO.Compression.CompressionLevel]::Optimal,$false)
$hash=(Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
[IO.File]::WriteAllText((Join-Path $OutputDirectory 'SHA256.txt'),$hash+'  '+[IO.Path]::GetFileName($archive)+[Environment]::NewLine)
Write-Output ('Built portable archive: '+[IO.Path]::GetFileName($archive))
