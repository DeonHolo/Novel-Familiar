[CmdletBinding()]
param([switch] $Test)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
  $argsForNative = @{}
  if ($Test) { $argsForNative.Test = $true }
  & (Join-Path $PSScriptRoot 'importer\Build-Importer.ps1') @argsForNative
  if ($LASTEXITCODE) { exit $LASTEXITCODE }
  & (Join-Path $PSScriptRoot 'local-engine\facts\Build-Evidence.ps1') @argsForNative
  if ($LASTEXITCODE) { exit $LASTEXITCODE }
  & (Join-Path $PSScriptRoot 'Build-Reader.ps1')
  if ($LASTEXITCODE) { exit $LASTEXITCODE }
  if ($Test) {
    & node --test qa/reader-api.test.mjs qa/coverage-api.test.mjs qa/note-cache.test.mjs qa/local-provider.test.mjs qa/model-lease.test.mjs qa/watch-revisions.test.mjs qa/packaged-assets.test.mjs local-engine/analysis.test.mjs
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
  }
} finally { Pop-Location }
