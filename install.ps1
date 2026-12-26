function Install-Sloplint {
    $ErrorActionPreference = 'Stop'
    Set-StrictMode -Version Latest
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    function Resolve-Tag([string]$Base) {
        if ($env:SLOPLINT_VERSION) {
            $tag = 'v' + $env:SLOPLINT_VERSION.TrimStart('v')
        } else {
            $request = [Net.HttpWebRequest]::Create("$Base/releases/latest")
            $request.AllowAutoRedirect = $false
            $response = $request.GetResponse()
            try {
                $tag = ([string]$response.Headers['Location']).Split('/')[-1]
            } finally {
                $response.Close()
            }
        }
        if ($tag -notmatch '^v\d+\.\d+\.\d+$') {
            throw "cannot resolve a release version from '$tag'"
        }
        $tag
    }

    function Get-Release([string]$Url, [string]$Path) {
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $Path
        } catch {
            throw "download failed: $Url ($($_.Exception.Message))"
        }
    }

    function Assert-SecureBase([string]$Base) {
        $uri = $null
        if (-not [Uri]::TryCreate($Base, [UriKind]::Absolute, [ref]$uri) -or -not $uri.Host) { throw 'SLOPLINT_BASE_URL must be an absolute URL with a host' }
        if ($uri.UserInfo) { throw 'SLOPLINT_BASE_URL must not contain credentials' }
        if ($uri.Scheme -ne 'https' -and -not ($uri.Scheme -eq 'http' -and $uri.IsLoopback)) { throw 'SLOPLINT_BASE_URL must use https unless the host is loopback' }
    }

    function Publish-EnvironmentChange {
        [Environment]::SetEnvironmentVariable('SLOPLINT_PATH_BROADCAST', '1', 'User')
        [Environment]::SetEnvironmentVariable('SLOPLINT_PATH_BROADCAST', $null, 'User')
    }

    if ([Environment]::OSVersion.Platform -ne 'Win32NT') {
        throw 'install.ps1 supports Windows only; use install.sh on Linux and macOS'
    }

    $base = if ($env:SLOPLINT_BASE_URL) { $env:SLOPLINT_BASE_URL } else { 'https://github.com/gosuda/sloplint' }
    Assert-SecureBase $base
    $installDir = if ($env:SLOPLINT_INSTALL_DIR) { $env:SLOPLINT_INSTALL_DIR } else { Join-Path $HOME '.local\bin' }
    $installDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($installDir)
    $machine = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    $target = switch ($machine) {
        'AMD64' { 'x86_64-pc-windows-msvc' }
        'ARM64' { 'aarch64-pc-windows-msvc' }
        default { throw "unsupported architecture $machine" }
    }

    $tag = Resolve-Tag $base
    $name = "sloplint-$tag-$target"
    $archive = "$name.zip"
    $work = Join-Path ([IO.Path]::GetTempPath()) ([IO.Path]::GetRandomFileName())
    New-Item -ItemType Directory -Path $work | Out-Null

    try {
        Write-Host "Downloading sloplint $tag for $target"
        Get-Release "$base/releases/download/$tag/$archive" (Join-Path $work $archive)
        Get-Release "$base/releases/download/$tag/$archive.sha256" (Join-Path $work "$archive.sha256")

        $checksumText = ([string](Get-Content -Raw (Join-Path $work "$archive.sha256"))).Trim()
        $checksumLines = @($checksumText -split '[\r\n]+' | Where-Object { $_ })
        if ($checksumLines.Count -ne 1 -or $checksumLines[0] -notmatch '^([0-9A-Fa-f]{64})\s+\*?(\S+)$') {
            throw "invalid checksum format in $archive.sha256"
        }
        $expected = $Matches[1]
        $namedAsset = $Matches[2]
        if ($namedAsset -cne $archive) {
            throw "checksum file $archive.sha256 names '$namedAsset', expected '$archive'"
        }
        $actual = (Get-FileHash -Algorithm SHA256 -Path (Join-Path $work $archive)).Hash
        if ($actual -ne $expected) {
            throw "checksum mismatch for ${archive}: expected '$expected', got '$actual'"
        }

        Expand-Archive -Path (Join-Path $work $archive) -DestinationPath $work
        New-Item -ItemType Directory -Force -Path $installDir | Out-Null
        $binary = Join-Path $installDir 'sloplint.exe'
        if (Test-Path -Path $binary -PathType Container) {
            throw "destination $binary is a directory"
        }
        $staged = Join-Path $installDir ".sloplint.$PID.$([IO.Path]::GetRandomFileName()).exe"
        try {
            Copy-Item -Path (Join-Path $work 'sloplint.exe') -Destination $staged -Force
            $want = "sloplint $($tag.TrimStart('v'))"
            $report = $null
            try {
                $report = (& $staged --version) -join ''
            } catch {
                throw 'the downloaded binary does not run on this system'
            }
            if ($LASTEXITCODE -ne 0) {
                throw 'the downloaded binary does not run on this system'
            }
            if ($report.Trim() -ne $want) {
                throw "the downloaded binary reports '$($report.Trim())', want '$want'"
            }
            Move-Item -Path $staged -Destination $binary -Force
        } finally {
            if (Test-Path -LiteralPath $staged) {
                Remove-Item -Force -LiteralPath $staged -ErrorAction SilentlyContinue
            }
        }
        $installed = (& $binary --version) -join ''
        if ($LASTEXITCODE -ne 0 -or $installed.Trim() -ne $want) {
            throw "the installed binary reports '$($installed.Trim())', want '$want'"
        }
    } finally {
        Remove-Item -Recurse -Force -Path $work -ErrorAction SilentlyContinue
    }

    Write-Host "Installed sloplint to $binary"

    if (-not $env:SLOPLINT_NO_MODIFY_PATH) {
        $environmentKey = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
        try {
            $hasPath = $environmentKey.GetValueNames() -contains 'Path'
            $userPath = [string]$environmentKey.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            if (($userPath -split ';') -notcontains $installDir) {
                $kind = if ($hasPath) { $environmentKey.GetValueKind('Path') } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
                $updated = (@($installDir, $userPath) | Where-Object { $_ }) -join ';'
                $environmentKey.SetValue('Path', $updated, $kind)
                Publish-EnvironmentChange
                Write-Host "Added $installDir to your user PATH. Open a new terminal to use sloplint."
            }
        } finally {
            $environmentKey.Close()
        }
        if (($env:Path -split ';') -notcontains $installDir) {
            $env:Path = "$installDir;$env:Path"
        }
    }
}

Install-Sloplint
