$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$installer = Join-Path $PSScriptRoot '../install.ps1'
$errors = $null
[System.Management.Automation.Language.Parser]::ParseFile($installer, [ref]$null, [ref]$errors) | Out-Null
if ($errors) { throw ($errors.Message -join "`n") }
if (-not $IsWindows) {
    try { & $installer } catch {
        if ($_.Exception.Message -like 'install.ps1 supports Windows only*') { return }
        throw
    }
    throw 'The Windows installer accepted a non-Windows host'
}

$root = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
$fixtureZip = Join-Path $root 'release.zip'
$env:SLOPLINT_VERSION = '1.2.3'
$env:SLOPLINT_NO_MODIFY_PATH = '1'
$env:SLOPLINT_INSTALL_DIR = Join-Path $root 'destination'
$env:SLOPLINT_BASE_URL = 'https://example.invalid/test'
$asset = 'sloplint-v1.2.3-x86_64-pc-windows-msvc.zip'
$env:PROCESSOR_ARCHITEW6432 = 'AMD64'

function Invoke-WebRequest {
    param([switch]$UseBasicParsing, [string]$Uri, [string]$OutFile)
    $url = "$env:SLOPLINT_BASE_URL/releases/download/v1.2.3/$asset"
    if ($Uri -eq $url) { Copy-Item $fixtureZip $OutFile }
    elseif ($Uri -eq "$url.sha256") { Set-Content -Path $OutFile -Value "$digest  $asset" -Encoding ascii }
    else { throw "Unexpected release URL: $Uri" }
}

New-Item -ItemType Directory -Path $root | Out-Null
try {
    $fixtureBinary = Join-Path $root 'sloplint.exe'
    Copy-Item (Get-Command node.exe).Source $fixtureBinary
    Compress-Archive -Path $fixtureBinary -DestinationPath $fixtureZip
    $digest = '0' * 64
    try {
        & $installer
        throw 'Installer accepted an invalid checksum'
    } catch {
        if ($_.Exception.Message -notlike 'checksum mismatch*') { throw }
    }
    $destination = Join-Path $env:SLOPLINT_INSTALL_DIR 'sloplint.exe'
    if (Test-Path $destination) { throw 'Installer wrote an unverified file' }
    $digest = (Get-FileHash $fixtureZip).Hash
    & $installer
    if ((Get-FileHash $destination).Hash -ne (Get-FileHash $fixtureBinary).Hash) {
        throw 'Installed binary differs from release'
    }
} finally {
    Remove-Item -Recurse -Force $root
}
