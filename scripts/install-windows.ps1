<#
.SYNOPSIS
Installs, updates, or uninstalls cpdir.exe for the current Windows user.
.DESCRIPTION
Installs cpdir into %LOCALAPPDATA%\Programs\cpdir (or %USERPROFILE%\.cargo\bin when -UseCargoInstall
is passed) and manages User PATH. Explorer context-menu registration remains strictly opt-in via
-WithContextMenu unless already registered, in which case updates refresh the existing target path.
Pass -Uninstall to remove installed binaries, User PATH entries, and HKCU context-menu keys.
#>
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\cpdir"),
    [switch]$UseCargoInstall,
    [switch]$WithContextMenu,
    [switch]$FromRelease,
    [switch]$NoPath,
    [switch]$Uninstall
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$repoOwner = "raulcv7-hub"
$repoName = "cpdir"
$dirVerbPath = "HKCU:\Software\Classes\Directory\shell\cpdir"
$bgVerbPath = "HKCU:\Software\Classes\Directory\Background\shell\cpdir"

function Get-CargoBinDir {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
    Join-Path $cargoHome "bin"
}

function Remove-FromUserPath {
    param([string]$TargetDir)
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    if ([string]::IsNullOrWhiteSpace($userPath)) {
        return
    }
    $normalized = $TargetDir.TrimEnd("\")
    $entries = @($userPath -split ";" | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    $kept = @($entries | Where-Object { $_.TrimEnd("\") -ine $normalized })
    if ($kept.Count -ne $entries.Count) {
        [Environment]::SetEnvironmentVariable("Path", ($kept -join ";"), "User")
        Write-Host "Removed $TargetDir from User PATH."
    }
}

function Copy-BinarySafely {
    param([string]$SourceExe, [string]$DestExe)
    $destDir = Split-Path -Parent $DestExe
    $null = New-Item -ItemType Directory -Path $destDir -Force
    try {
        Copy-Item -LiteralPath $SourceExe -Destination $DestExe -Force
    }
    catch {
        throw "Failed to write $DestExe (close any running cpdir window and try again): $($_.Exception.Message)"
    }
}

function Test-ContextMenuRegistered {
    (Test-Path -LiteralPath $dirVerbPath) -or (Test-Path -LiteralPath $bgVerbPath)
}

function Remove-ContextMenuKeys {
    $removed = $false
    foreach ($keyPath in @($dirVerbPath, $bgVerbPath)) {
        if (Test-Path -LiteralPath $keyPath) {
            Remove-Item -LiteralPath $keyPath -Recurse -Force
            $removed = $true
        }
    }
    if ($removed) {
        Write-Host "Removed Explorer HKCU context menu keys."
    }
}

function Invoke-CpdirUninstall {
    Remove-ContextMenuKeys

    $localExe = Join-Path $InstallDir "cpdir.exe"
    if (Test-Path -LiteralPath $localExe) {
        try {
            Remove-Item -LiteralPath $localExe -Force
            Write-Host "Removed $localExe."
        }
        catch {
            throw "Failed to remove $localExe (close any running cpdir window and try again): $($_.Exception.Message)"
        }
    }
    if (Test-Path -LiteralPath $InstallDir) {
        $remaining = @(Get-ChildItem -LiteralPath $InstallDir -Force)
        if ($remaining.Count -eq 0) {
            Remove-Item -LiteralPath $InstallDir -Force
        }
    }
    Remove-FromUserPath -TargetDir $InstallDir

    $cargoExe = Join-Path (Get-CargoBinDir) "cpdir.exe"
    if (Test-Path -LiteralPath $cargoExe) {
        $cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
        if ($cargoCmd) {
            $prevEap = $ErrorActionPreference
            $ErrorActionPreference = "Continue"
            try {
                # PowerShell 5.1 turns redirected native stderr into a terminating error under Stop.
                $null = & cargo uninstall cpdir-cli 2>&1
            }
            finally {
                $ErrorActionPreference = $prevEap
            }
        }
        if (Test-Path -LiteralPath $cargoExe) {
            try {
                Remove-Item -LiteralPath $cargoExe -Force
            }
            catch {
                throw "Failed to remove $cargoExe (close any running cpdir window and try again): $($_.Exception.Message)"
            }
        }
        Write-Host "Removed $cargoExe."
    }

    $leftovers = @(Get-Command cpdir -All -CommandType Application -ErrorAction SilentlyContinue)
    foreach ($item in $leftovers) {
        Write-Warning "Another cpdir binary remains on PATH at: $($item.Source)"
    }
    Write-Host "Uninstall complete."
}

function Warn-ShadowedBinaries {
    param([string]$InstalledExe)
    $resolvedInstalled = [System.IO.Path]::GetFullPath($InstalledExe)
    $candidates = @((Join-Path $InstallDir "cpdir.exe"), (Join-Path (Get-CargoBinDir) "cpdir.exe"))
    $pathMatches = @(Get-Command cpdir -All -CommandType Application -ErrorAction SilentlyContinue)
    foreach ($cmd in $pathMatches) {
        $candidates += $cmd.Source
    }

    $seen = @{}
    foreach ($cand in $candidates) {
        if (-not $cand -or -not (Test-Path -LiteralPath $cand)) {
            continue
        }
        $full = [System.IO.Path]::GetFullPath($cand)
        $lower = $full.ToLowerInvariant()
        if ($seen.ContainsKey($lower)) {
            continue
        }
        $seen[$lower] = $true
        if ($full -ine $resolvedInstalled) {
            Write-Warning "Another cpdir.exe exists at '$full' and may shadow '$resolvedInstalled' on PATH. Run '.\scripts\install-windows.ps1 -Uninstall' first or delete the duplicate."
        }
    }
}

if ($Uninstall) {
    Invoke-CpdirUninstall
    return
}

$hasLocalRepo = $false
if ($PSScriptRoot) {
    $repoRoot = Split-Path -Parent $PSScriptRoot
    if (Test-Path -LiteralPath (Join-Path $repoRoot "Cargo.toml")) {
        $hasLocalRepo = $true
    }
}

if ($hasLocalRepo -and -not $FromRelease) {
    $null = Get-Command cargo -ErrorAction Stop

    Push-Location $repoRoot
    try {
        if ($UseCargoInstall) {
            Write-Host "Installing cpdir via cargo install --locked..."
            & cargo install --path . --locked --force
            if ($LASTEXITCODE -ne 0) {
                throw "cargo install failed with exit code $LASTEXITCODE"
            }
            $installedExe = Join-Path (Get-CargoBinDir) "cpdir.exe"
        }
        else {
            Write-Host "Building cpdir release binary (--locked)..."
            & cargo build --release --locked
            if ($LASTEXITCODE -ne 0) {
                throw "cargo build failed with exit code $LASTEXITCODE"
            }

            $builtExe = Join-Path $repoRoot "target\release\cpdir.exe"
            if (-not (Test-Path -LiteralPath $builtExe)) {
                throw "Release binary not found at $builtExe"
            }

            $installedExe = Join-Path $InstallDir "cpdir.exe"
            Copy-BinarySafely -SourceExe $builtExe -DestExe $installedExe
        }
    }
    finally {
        Pop-Location
    }
}
else {
    Write-Host "Fetching latest release from https://github.com/$repoOwner/$repoName..."
    $zipUrl = "https://github.com/$repoOwner/$repoName/releases/latest/download/cpdir-windows-x86_64.zip"
    $shaUrl = "https://github.com/$repoOwner/$repoName/releases/latest/download/cpdir-windows-x86_64.zip.sha256"

    $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("cpdir_install_" + [System.Guid]::NewGuid().ToString("N"))
    $null = New-Item -ItemType Directory -Path $tempDir -Force
    try {
        $zipFile = Join-Path $tempDir "cpdir-windows-x86_64.zip"
        $shaFile = Join-Path $tempDir "cpdir-windows-x86_64.zip.sha256"

        Invoke-WebRequest -Uri $zipUrl -OutFile $zipFile -UseBasicParsing
        Invoke-WebRequest -Uri $shaUrl -OutFile $shaFile -UseBasicParsing

        $expectedHash = ((Get-Content -LiteralPath $shaFile -Raw).Trim() -split "\s+")[0].ToLowerInvariant()
        $actualHash = (Get-FileHash -LiteralPath $zipFile -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($expectedHash -ne $actualHash) {
            throw "Checksum verification failed! Expected: $expectedHash, got: $actualHash"
        }

        Expand-Archive -LiteralPath $zipFile -DestinationPath $tempDir -Force
        $extractedExe = Join-Path $tempDir "cpdir.exe"
        if (-not (Test-Path -LiteralPath $extractedExe)) {
            throw "Extracted archive did not contain cpdir.exe"
        }

        $installedExe = Join-Path $InstallDir "cpdir.exe"
        Copy-BinarySafely -SourceExe $extractedExe -DestExe $installedExe
    }
    finally {
        Remove-Item -LiteralPath $tempDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}

if (-not $NoPath -and -not $UseCargoInstall) {
    $userPath = [Environment]::GetEnvironmentVariable("Path", "User")
    $entries = @()
    if (-not [string]::IsNullOrWhiteSpace($userPath)) {
        $entries = @($userPath -split ";" | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    }

    $normalizedTarget = $InstallDir.TrimEnd("\")
    $alreadyPresent = @($entries | Where-Object { $_.TrimEnd("\") -ieq $normalizedTarget })
    if ($alreadyPresent.Count -eq 0) {
        $updatedPath = ($entries + $InstallDir) -join ";"
        [Environment]::SetEnvironmentVariable("Path", $updatedPath, "User")
        $env:Path = "$env:Path;$InstallDir"
        Write-Host "Added $InstallDir to User PATH. Open a new terminal to invoke 'cpdir'."
    }
}

Write-Host "Installed cpdir binary at: $installedExe"

if ($WithContextMenu) {
    Write-Host "Registering optional HKCU Windows Explorer context menu..."
    & $installedExe install --yes
    if ($LASTEXITCODE -ne 0) {
        throw "cpdir install --yes failed with exit code $LASTEXITCODE"
    }
}
elseif (Test-ContextMenuRegistered) {
    Write-Host "Refreshing existing HKCU Windows Explorer context menu target..."
    & $installedExe install --yes
    if ($LASTEXITCODE -ne 0) {
        throw "cpdir install --yes failed with exit code $LASTEXITCODE"
    }
}
else {
    Write-Host "Registry untouched. Run 'cpdir' from any folder in a terminal (or 'cpdir install' if you later want Explorer integration)."
}

Warn-ShadowedBinaries -InstalledExe $installedExe