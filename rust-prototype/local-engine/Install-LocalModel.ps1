[CmdletBinding()]param([switch]$RuntimeOnly,[string]$InferenceDir=$env:READER_INFERENCE_DIR,[ValidateSet('e2b','e4b','12b')][string]$Model='e2b')
$ErrorActionPreference='Stop'
$dir=Join-Path (Split-Path $PSScriptRoot) '.tools\inference'
if($InferenceDir){
    if($InferenceDir -notmatch '^[a-zA-Z]:[\\/]'){throw 'Use an absolute local drive path, not a network location.'}
    $dir=[IO.Path]::GetFullPath($InferenceDir)
}
[void][IO.Directory]::CreateDirectory($dir)
function Receive-Pinned([string]$Url,[string]$Name,[long]$Bytes,[string]$Sha) {
    $dest=Join-Path $dir $Name
    if(Test-Path -LiteralPath $dest) {
        if((Get-Item -LiteralPath $dest).Length -eq $Bytes -and (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash -eq $Sha){return $dest}
        throw "Existing $Name failed verification. Move it aside before retrying."
    }
    $temp=$dest+'.part'
    Write-Host ("Downloading {0:N0} bytes for {1} into the project's ignored .tools directory." -f $Bytes,$Name)
    & curl.exe --fail --location --retry 2 --continue-at - --output $temp $Url
    if($LASTEXITCODE -ne 0){throw "Download failed; partial file retained for resume."}
    if((Get-Item -LiteralPath $temp).Length -ne $Bytes -or (Get-FileHash -LiteralPath $temp -Algorithm SHA256).Hash -ne $Sha){throw "Incomplete or invalid $Name; not installed."}
    Move-Item -LiteralPath $temp -Destination $dest
    return $dest
}
$zip=Receive-Pinned 'https://github.com/ggml-org/llama.cpp/releases/download/b13801/llama-b13801-bin-win-vulkan-x64.zip' 'llama-b13801-bin-win-vulkan-x64.zip' 31226274 '302b14a070213d5d51ffa39feb1ca55e1036f3a86ca02278d364af42b5b481a1'
Expand-Archive -LiteralPath $zip -DestinationPath (Join-Path $dir 'llama-b13801') -Force
if(!$RuntimeOnly -and $Model -eq '12b') {
    $null=Receive-Pinned 'https://huggingface.co/ggml-org/gemma-4-12B-it-GGUF/resolve/501d13dba70e3c02b1b12c78fd9e6b08ad413960/gemma-4-12B-it-Q4_0.gguf?download=true' 'gemma-4-12B-it-Q4_0.gguf' 7219673216 '3712b9bd32cae83a22f67ee7a4466d8d7a4f21646ac8a07d19bf9418e8767a70'
}
if(!$RuntimeOnly -and $Model -eq 'e2b'){
    $null=Receive-Pinned 'https://huggingface.co/ggml-org/gemma-4-E2B-it-GGUF/resolve/2a8538c2e2d4687953a86c422c7c623cfd022880/gemma-4-E2B-it-Q4_0.gguf?download=true' 'gemma-4-E2B-it-Q4_0.gguf' 2841481184 '8e30dff3ac4c8434c49a7036fa15564bdbb6044e42bf04550bf1a096ad7e6a52'
}
if(!$RuntimeOnly -and $Model -eq 'e4b'){
    $null=Receive-Pinned 'https://huggingface.co/ggml-org/gemma-4-E4B-it-GGUF/resolve/8903cb408c7df39cde2ed15fac397e6d7be92951/gemma-4-E4B-it-Q4_0.gguf?download=true' 'gemma-4-E4B-it-Q4_0.gguf' 4590807392 'a555b900214b477d8880e7832e0b8925e139b0159640036b09fe472b6f2097f2'
}
Write-Host 'Setup complete. No Windows service installed. Model starts on explicit analysis only.'