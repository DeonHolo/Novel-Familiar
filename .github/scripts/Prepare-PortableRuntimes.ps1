[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$ReaderDirectory,
  [Parameter(Mandatory)][string]$ScratchDirectory
)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$reader=(Resolve-Path -LiteralPath $ReaderDirectory).Path
$job=(Resolve-Path -LiteralPath $ScratchDirectory).Path
foreach($name in @('.tools/node','.tools/pdf-python')){
  if(Test-Path -LiteralPath (Join-Path $reader $name)){throw 'Runtimes require a fresh output directory.'}
}
function Fetch-Verified([string]$Url,[string]$File,[string]$Sha) {
  Invoke-WebRequest -Uri $Url -OutFile $File -MaximumRedirection 5
  if ((Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash -ne $Sha) { throw 'Downloaded dependency failed checksum verification.' }
}
function Unzip([string]$File,[string]$Destination) {
  [void][System.IO.Directory]::CreateDirectory($Destination)
  [System.IO.Compression.ZipFile]::ExtractToDirectory($File,$Destination)
}
function Copy-One([string]$Source,[string]$Destination) {
  $entry=Get-Item -LiteralPath $Source
  if ($entry.PSIsContainer -or ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'Unexpected runtime file type.' }
  $null=New-Item -ItemType Directory -Force -Path (Split-Path -Parent $Destination)
  Copy-Item -LiteralPath $Source -Destination $Destination
}
# Download known runtime releases; bundled files are verified before inclusion.
# Node includes its own copyright/license notices. Embeddable Python avoids a
# machine install; explicit _pth only enables its own pypdf wheel.
$nodeZip=Join-Path $job 'node.zip'
Fetch-Verified 'https://nodejs.org/dist/v26.14.0/node-v26.14.0-win-x64.zip' $nodeZip '3a86e25cddbf8d669289f91130c59ba6b0d4a0f4726a5a1d85f26ea50806920c'
Unzip $nodeZip (Join-Path $job 'node')
$nodeDir=Join-Path $job 'node/node-v26.14.0-win-x64'
foreach($file in @('node.exe','LICENSE')) { Copy-One (Join-Path $nodeDir $file) (Join-Path $reader ('.tools/node/'+$file)) }
$node=Join-Path $reader '.tools/node/node.exe'
if ((& $node --version) -ne 'v26.14.0') { throw 'Node runtime version mismatch.' }

$pyZip=Join-Path $job 'python.zip'
Fetch-Verified 'https://www.python.org/ftp/python/3.14.11/python-3.14.11-embeddable-amd64.zip' $pyZip '516a66eb4ac3e0ae7d3ec16ae637f7857b4e7e50bfd7655a66a3c483cfbc8c47'
$pyDir=Join-Path $reader '.tools/pdf-python/Scripts'
Unzip $pyZip $pyDir
$wheel=Join-Path $job 'pypdf.whl'
Fetch-Verified 'https://files.pythonhosted.org/packages/22/9e/d1dfa9f3fe72390050fff365c34137aab93f9d46771046fdd33ba0281ada/pypdf-7.4.2-py3-none-any.whl' $wheel '50c057d2928b337757944aff50d9da4f72666381f9f94f3684f490f1380bd3f7'
Unzip $wheel (Join-Path $pyDir 'Lib/site-packages')
[IO.File]::WriteAllLines((Join-Path $pyDir 'python314._pth'),[string[]]@('python314.zip','.','Lib/site-packages'))
$env:READER_PDF_PYTHON=Join-Path $pyDir 'python.exe'
if ((& $env:READER_PDF_PYTHON -I -X utf8 -c 'import pypdf; print(pypdf.__version__)') -ne '7.4.2') { throw 'PDF runtime verification failed.' }
Write-Output 'Verified portable Node and Python PDF runtimes.'