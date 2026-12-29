[CmdletBinding()]
param(
  [Parameter(Mandatory)][string]$Directory,
  [Parameter(Mandatory)][string]$Tools,
  [Parameter(Mandatory)][string]$Repository,
  [Parameter(Mandatory)][string]$Tag
)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$Directory=(Resolve-Path -LiteralPath $Directory).Path
$Tools=(Resolve-Path -LiteralPath $Tools).Path
if ($Repository -notmatch '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$' -or $Tag -notmatch '^reader-v(\d+\.\d+\.\d+)$') { throw 'Invalid release repository or version tag.' }
$version=$Tag.Substring(8)
$archiveName="NovelFamiliar-$version-windows-x64-portable.zip"
$archive=Join-Path $Directory $archiveName
$checksum=Join-Path $Directory 'SHA256.txt'
if (@(Get-ChildItem -LiteralPath $Directory -File -Force).Count -ne 2 -or
    !(Test-Path -LiteralPath $archive -PathType Leaf) -or !(Test-Path -LiteralPath $checksum -PathType Leaf)) { throw 'Unexpected release artifact set.' }
if ([string]::IsNullOrWhiteSpace($env:TAURI_SIGNING_PRIVATE_KEY) -or
    [string]::IsNullOrEmpty($env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD) -or
    [string]::IsNullOrWhiteSpace($env:READER_UPDATER_PUBLIC_KEY)) { throw 'Missing protected release signing credentials.' }
$hash=(Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
if (([IO.File]::ReadAllText($checksum)).Trim() -ne "$hash  $archiveName") { throw 'Release archive checksum mismatch.' }
# No private key passed on argv or printed. Tauri expects base64-encoded key contents.
$signer=Join-Path $Tools 'node_modules/@tauri-apps/cli/tauri.js'
$verifier=@(Get-ChildItem -LiteralPath (Join-Path $Tools 'verify-bin') -Recurse -File -Filter 'minisign.exe')
if ($verifier.Count -ne 1) { throw 'Official public-key verifier not available.' }
$verifyTemp=Join-Path ([IO.Path]::GetTempPath()) ('reader-verify-'+[guid]::NewGuid().ToString('N'))
$null=New-Item -ItemType Directory -Path $verifyTemp
$pubfile=Join-Path $verifyTemp 'trusted.pub'
# Tauri stores a base64 encoding of the standard Minisign public-key text.
[IO.File]::WriteAllBytes($pubfile,[Convert]::FromBase64String($env:READER_UPDATER_PUBLIC_KEY.Trim()))
function Sign-And-Verify([string]$File) {
  $sig=$File+'.sig'
  if (Test-Path -LiteralPath $sig) { throw 'Refusing to overwrite existing signature.' }
  & node.exe $signer signer sign --app-version $version $File | Out-Null
  if (!(Test-Path -LiteralPath $sig -PathType Leaf) -or (Get-Item -LiteralPath $sig).Length -lt 32) { throw 'Missing signature.' }
  $decoded=Join-Path $verifyTemp ([IO.Path]::GetFileName($File)+'.minisig')
  [IO.File]::WriteAllBytes($decoded,[Convert]::FromBase64String(([IO.File]::ReadAllText($sig)).Trim()))
  # The official Windows verifier can have MAX_PATH limits; verify an exact
  # local copy in a short system temp location, checking bytes stayed identical.
  $verifyFile=Join-Path $verifyTemp ([IO.Path]::GetFileName($File))
  Copy-Item -LiteralPath $File -Destination $verifyFile
  if ((Get-FileHash -LiteralPath $File).Hash -ne (Get-FileHash -LiteralPath $verifyFile).Hash) { throw 'Verification copy differs.' }
  try{
    & $verifier[0].FullName -V -m $verifyFile -p $pubfile -x $decoded -q
    if ($LASTEXITCODE) { throw 'Artifact signature did not verify against the pinned public key.' }
  } finally {
    Remove-Item -LiteralPath $verifyFile,$decoded -Force
  }
}
Sign-And-Verify $archive
$manifest=Join-Path $Directory 'portable-latest.json'
$data=[ordered]@{
  format='reading-room-portable-v1'
  version=$version
  channel='portable-windows-x64'
  published_at=[DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
  platforms=[ordered]@{'windows-x86_64'=[ordered]@{
    file=$archiveName
    url="https://github.com/$Repository/releases/download/$Tag/$archiveName"
    sha256=$hash
    size=(Get-Item -LiteralPath $archive).Length
    signature=([IO.File]::ReadAllText($archive+'.sig')).Trim()
  }}
}
[IO.File]::WriteAllText($manifest,($data | ConvertTo-Json -Depth 6),[Text.UTF8Encoding]::new($false))
Sign-And-Verify $manifest
Write-Output 'Portable archive and manifest signed and independently verified; not published.'
