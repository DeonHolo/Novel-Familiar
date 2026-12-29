param([switch]$SkipCargo,[switch]$ReviewFixtures,[switch]$PrivateFixtures)
if ($PrivateFixtures) { $ReviewFixtures=$true }
if ($SkipCargo -and $ReviewFixtures) { throw "Build fixture mode explicitly, without SkipCargo." }
$ErrorActionPreference='Stop'
$base = $PSScriptRoot
Set-Location -LiteralPath $base
$local = Join-Path $base '.tools'
if(Test-Path (Join-Path $local 'cargo/bin/cargo.exe')){
    $env:CARGO_HOME=Join-Path $local 'cargo'; $env:RUSTUP_HOME=Join-Path $local 'rustup'
    $env:Path="$(Join-Path $env:CARGO_HOME 'bin');$env:Path"
}
# Only dlltool is exposed, leaving rustc to select its own self-contained host linker.
$helper=Join-Path $local "host-helpers"
if(Test-Path $helper){$env:Path="$helper;$env:Path"}
$env:CARGO_TARGET_DIR=Join-Path $base 'target'
# Even when the caller just compiled, ask Cargo to verify feature selection before reusing a cached artifact.
    $featureArgs=@()
    if($PrivateFixtures){
        if(!(Test-Path -LiteralPath (Join-Path $base 'private-review/fixture.rs'))){throw 'The optional private review source is unavailable.'}
        $featureArgs=@('--features','private-fixtures')
    }elseif($ReviewFixtures){$featureArgs=@('--features','review-fixtures')}
    & cargo build --offline --locked --target wasm32-unknown-unknown --release --lib @featureArgs -j 3
    if($LASTEXITCODE){exit $LASTEXITCODE}
$lock=[IO.File]::ReadAllText((Join-Path $base 'Cargo.lock'))
$version=[regex]::Match($lock,'name = "wasm-bindgen"\r?\nversion = "([^"]+)"').Groups[1].Value
$cli=Join-Path $local "wasm-bindgen-$version-x86_64-pc-windows-msvc/wasm-bindgen.exe"
if(!(Test-Path -LiteralPath $cli)) {$cli=(Get-Command wasm-bindgen -ErrorAction Stop).Source}
$actual=& $cli --version
if($actual -ne "wasm-bindgen $version"){throw "Matching wasm-bindgen $version is required; found $actual"}
# Keep generated staging data private; the dev server holds the last successful
# bundle in memory until compilation, bindgen and all copies have succeeded.
$stage=Join-Path $base $(if($PrivateFixtures){'dist-private-review-build'}elseif($ReviewFixtures){'dist-review-build'}else{'dist-build'})
$pkg=Join-Path $stage 'pkg'
$null=New-Item -ItemType Directory -Force -Path $pkg
& $cli (Join-Path $env:CARGO_TARGET_DIR 'wasm32-unknown-unknown/release/iggy_reader.wasm') --target web --no-typescript --out-dir $pkg
if($LASTEXITCODE){exit $LASTEXITCODE}
$dist=Join-Path $base $(if($PrivateFixtures){'dist-private-review'}elseif($ReviewFixtures){'dist-review'}else{'dist'})
$marker=Join-Path $dist 'LOCAL-PRIVATE-REVIEW.txt'
# Never mix old test assets into an ordinary build. Preserve rather than delete
# a legacy output folder. The live server serves its last complete memory snapshot.
if(!$ReviewFixtures -and ((Test-Path -LiteralPath $marker) -or (Test-Path -LiteralPath (Join-Path $dist 'assets/private')) -or (Test-Path -LiteralPath (Join-Path $dist 'assets/books')))){
    $rootPath=(Get-Item -LiteralPath $base).FullName
    if((Get-Item -LiteralPath $dist).FullName -ne [IO.Path]::Combine($rootPath,'dist')){throw 'Unexpected previous output folder.'}
    $parent=Join-Path $local 'review-build-backups'
    $null=New-Item -ItemType Directory -Force -Path $parent
    foreach($dir in @($local,$parent,$dist)){if((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Refusing to move a linked build folder.'}}
    $backup=Join-Path $parent ('dist-'+[Guid]::NewGuid().ToString('N'))
    if([IO.Path]::GetDirectoryName([IO.Path]::GetFullPath($backup)) -ne [IO.Path]::Combine($rootPath,'.tools','review-build-backups')){throw 'Unexpected build backup path.'}
    [IO.Directory]::Move($dist,$backup)
}
$null=New-Item -ItemType Directory -Path $dist,(Join-Path $dist 'pkg') -Force
if($PrivateFixtures){ [IO.File]::WriteAllText($marker,'Local private book review. Do not share or publish this dist, its assets or its WASM.') }
foreach($name in @('iggy_reader.js','iggy_reader_bg.wasm')){Copy-Item -LiteralPath (Join-Path $pkg $name) -Destination (Join-Path $dist ('pkg/'+$name)) -Force}
if($ReviewFixtures){
    $dest=Join-Path $dist 'assets/books';$null=New-Item -ItemType Directory -Path $dest -Force
    Get-ChildItem -LiteralPath (Join-Path $base 'assets/books') -File -Filter '*.svg' | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $dest $_.Name) -Force }
}
if($PrivateFixtures -and (Test-Path -LiteralPath (Join-Path $base 'private-review/covers'))) {
    $dest=Join-Path $dist 'assets/private';$null=New-Item -ItemType Directory -Path $dest -Force
    Get-ChildItem -LiteralPath (Join-Path $base 'private-review/covers') -File | Where-Object Extension -in '.jpg','.jpeg','.png','.webp' | ForEach-Object {Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $dest $_.Name) -Force}
}
foreach($name in @('index.html','boot.js','styles.css')) {Copy-Item -LiteralPath (Join-Path $base $name) -Destination (Join-Path $dist $name) -Force}
Write-Output ('Built local reader: '+$dist)
