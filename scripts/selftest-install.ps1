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

function New-Stub([string]$Path, [string]$Version) {
    $csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    if (-not (Test-Path $csc)) { throw "csc.exe not found at $csc" }
    $sourcePath = [IO.Path]::ChangeExtension($Path, '.cs')
    $source = @"
public static class Stub {
    public static int Main(string[] args) {
        System.Console.WriteLine("sloplint $Version");
        return 0;
    }
}
"@
    Set-Content -Path $sourcePath -Value $source -Encoding ascii
    & $csc /nologo /target:exe "/out:$Path" $sourcePath | Out-Null
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $Path)) { throw "csc.exe failed for $Path" }
}

$root = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
$fixtureZip = Join-Path $root 'release.zip'
$env:SLOPLINT_VERSION = '1.2.3'
$env:SLOPLINT_NO_MODIFY_PATH = '1'
$env:SLOPLINT_INSTALL_DIR = Join-Path $root 'destination'
$env:SLOPLINT_BASE_URL = 'https://example.invalid/test'
$asset = 'sloplint-v1.2.3-x86_64-pc-windows-msvc.zip'
$checksumLine = ''
$env:PROCESSOR_ARCHITEW6432 = 'AMD64'
$digest = '0' * 64

function Invoke-WebRequest {
    param([switch]$UseBasicParsing, [string]$Uri, [string]$OutFile)
    $url = "$env:SLOPLINT_BASE_URL/releases/download/v1.2.3/$asset"
    if ($Uri -eq $url) { Copy-Item $fixtureZip $OutFile }
    elseif ($Uri -eq "$url.sha256") { Set-Content -Path $OutFile -Value $checksumLine -Encoding ascii }
    else { throw "Unexpected release URL: $Uri" }
}

function Set-Release([string]$Binary) {
    New-Item -ItemType Directory -Force -Path $root | Out-Null
    Copy-Item $Binary (Join-Path $root 'sloplint.exe') -Force
    if (Test-Path $fixtureZip) { Remove-Item $fixtureZip }
    Compress-Archive -Path (Join-Path $root 'sloplint.exe') -DestinationPath $fixtureZip
    $script:digest = (Get-FileHash $fixtureZip).Hash.ToLowerInvariant()
    $script:checksumLine = "$($script:digest)  $asset"
}

New-Item -ItemType Directory -Path $root | Out-Null
try {
    $good = Join-Path $root 'stub-good.exe'
    $wrong = Join-Path $root 'stub-wrong.exe'
    New-Stub $good '1.2.3'
    New-Stub $wrong '0.9.9'
    $destination = Join-Path $env:SLOPLINT_INSTALL_DIR 'sloplint.exe'

    Set-Release $good
    $checksumLine = "$('0' * 64)  $asset"
    try {
        & $installer
        throw 'Installer accepted an invalid checksum'
    } catch {
        if ($_.Exception.Message -notlike 'checksum mismatch*') { throw }
    }
    if (Test-Path $destination) { throw 'Installer wrote an unverified file' }

    Set-Release $good
    $checksumLine = 'not-a-sha256'
    try {
        & $installer
        throw 'Installer accepted a malformed checksum file'
    } catch {
        if ($_.Exception.Message -notlike 'invalid checksum format*') { throw }
    }
    if (Test-Path $destination) { throw 'Installer wrote a file from a malformed checksum' }

    Set-Release $good
    $checksumLine = "$digest  wrong-archive.zip"
    try {
        & $installer
        throw 'Installer accepted a checksum naming another archive'
    } catch {
        if ($_.Exception.Message -notlike "*names 'wrong-archive.zip'*") { throw }
    }
    if (Test-Path $destination) { throw 'Installer wrote a file from a wrong-name checksum' }

    Set-Release $good
    & $installer
    if ((Get-FileHash $destination).Hash -ne (Get-FileHash $good).Hash) {
        throw 'Installed binary differs from release'
    }

    Set-Release $wrong
    $before = (Get-FileHash $destination).Hash
    try {
        & $installer
        throw 'Installer accepted a binary reporting another version'
    } catch {
        if ($_.Exception.Message -notlike "*want 'sloplint 1.2.3'*") { throw }
    }
    if ((Get-FileHash $destination).Hash -ne $before) {
        throw 'Wrong-version binary replaced the previous file'
    }
    $leftovers = @(Get-ChildItem -Force -Path $env:SLOPLINT_INSTALL_DIR | Where-Object { $_.Name -ne 'sloplint.exe' })
    if ($leftovers.Count -ne 0) {
        throw "Failed staging left files behind: $($leftovers.Name -join ', ')"
    }

    Remove-Item -Force $destination
    New-Item -ItemType Directory -Path $destination | Out-Null
    Set-Content -Path (Join-Path $destination 'keep.txt') -Value 'sentinel'
    Set-Release $good
    try {
        & $installer
        throw 'Installer accepted a directory at the destination'
    } catch {
        if ($_.Exception.Message -notlike '*is a directory*') { throw }
    }
    if (-not (Test-Path (Join-Path $destination 'keep.txt'))) {
        throw 'Directory destination lost its contents'
    }
} finally {
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}
