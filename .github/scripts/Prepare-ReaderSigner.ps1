[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$OutputDirectory=[IO.Path]::GetFullPath($OutputDirectory)
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Use a new signing tools directory.' }
$null=New-Item -ItemType Directory -Path $OutputDirectory
# Official prebuilt Tauri CLI 2.13.1 and its exact native Windows binding.
# Verify npm registry's published SHA-512 integrity without executing npm scripts.
function Receive-OfficialPackage([string]$Uri,[string]$Integrity,[string]$PackageName) {
  $file=Join-Path $OutputDirectory ($PackageName+'.tgz')
  Invoke-WebRequest -Uri $Uri -OutFile $file
  $actual=[Convert]::ToBase64String([Convert]::FromHexString((Get-FileHash -LiteralPath $file -Algorithm SHA512).Hash))
  if ($actual -ne $Integrity) { throw 'Official Tauri CLI package integrity mismatch.' }
  $dir=Join-Path $OutputDirectory ('node_modules/@tauri-apps/'+$PackageName)
  $null=New-Item -ItemType Directory -Force -Path $dir
  & tar.exe -xzf $file -C $dir --strip-components 1
}
Receive-OfficialPackage 'https://registry.npmjs.org/@tauri-apps/cli/-/cli-2.13.1.tgz' 'vWZwWKQonYVj82KWxLXXfY4v6wao53t+yFaDvwe+widsox7UJ2yJlzM/RKPFRyjNABkg9RTG6m7QprmZuyHk7g==' 'cli'
Receive-OfficialPackage 'https://registry.npmjs.org/@tauri-apps/cli-win32-x64-msvc/-/cli-win32-x64-msvc-2.13.1.tgz' 'FR5e6ti5NKQxoq8fZ3CIYHg+vXIToeLqoZrWmxFvL4RexfKSzdXvm/1ZBtjSYL6EEZoXqYGn/iLzxUT6CrHJFQ==' 'cli-win32-x64-msvc'
$zip=Join-Path $OutputDirectory 'minisign.zip'
Invoke-WebRequest -Uri 'https://github.com/jedisct1/minisign/releases/download/2.0.1/minisign-2.0.1-win64.zip' -OutFile $zip
if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne 'c96dba875b7b8ad9c0e5f1341182ee1854f03f8b0315dfd7faa39a9770297bf9') { throw 'Signature verifier failed dependency checksum.' }
Expand-Archive -LiteralPath $zip -DestinationPath (Join-Path $OutputDirectory 'minisign')
$minisign=@(Get-Item -LiteralPath (Join-Path $OutputDirectory 'minisign/minisign-win64/x86_64/minisign.exe'))
if ($minisign.Count -ne 1) { throw 'Missing or ambiguous signature verifier binary.' }
$null=New-Item -ItemType Directory -Path (Join-Path $OutputDirectory 'verify-bin')
Copy-Item -LiteralPath $minisign[0].DirectoryName -Destination (Join-Path $OutputDirectory 'verify-bin/runtime') -Recurse
$cli=Join-Path $OutputDirectory 'node_modules/@tauri-apps/cli/tauri.js'
if (!(Test-Path -LiteralPath $cli)) { throw 'Official CLI entry point missing.' }
& node.exe $cli signer sign --help | Out-Null
