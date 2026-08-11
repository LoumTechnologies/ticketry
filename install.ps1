# Install ticketry (CLI) and ticketry-mcp (MCP server) on Windows.
#
# Usage:
#   irm https://raw.githubusercontent.com/LoumTechnologies/ticketry/master/install.ps1 | iex
#
# Install a specific version:
#   $env:VERSION = "v0.1.0"; irm https://raw.githubusercontent.com/LoumTechnologies/ticketry/master/install.ps1 | iex
#
# Override install directory:
#   $env:TICKETRY_INSTALL_DIR = "C:\Tools"; irm ... | iex
param(
    [string]$Version    = $env:VERSION,
    [string]$InstallDir = $(if ($env:TICKETRY_INSTALL_DIR) { $env:TICKETRY_INSTALL_DIR }
                            else { "$env:LOCALAPPDATA\Programs\ticketry" }),
    [switch]$SkipVerify = [bool]$env:SKIP_VERIFY
)

$ErrorActionPreference = "Stop"
# GitHub requires TLS 1.2+; Windows PowerShell 5.1 does not always default to it.
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$Repo = "LoumTechnologies/ticketry"

# Only an x64 build is published. Windows on ARM runs it under emulation.
$Target = "x86_64-pc-windows-msvc"
if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") {
    Write-Host "Note: no native ARM64 build yet — installing the x64 build, which Windows runs under emulation."
}

# ── Resolve version ──────────────────────────────────────────────────────────
if (-not $Version) {
    try {
        $Release = Invoke-RestMethod "https://api.github.com/repos/$Repo/releases/latest"
        $Version = $Release.tag_name
    } catch {
        throw @"
Could not determine the latest release of $Repo.
The repository may have no published releases yet. Check
https://github.com/$Repo/releases, or install from source with:
    cargo install --git https://github.com/$Repo ticketry-cli ticketry-mcp
"@
    }
}

# ── Download and install ─────────────────────────────────────────────────────
$Tmp = Join-Path ([System.IO.Path]::GetTempPath()) ([System.IO.Path]::GetRandomFileName())
New-Item -ItemType Directory -Path $Tmp | Out-Null
$Base = "https://github.com/$Repo/releases/download/$Version"

# Checksums are published alongside the binaries. Absent on very old releases,
# in which case we warn rather than fail.
$Sums = $null
if (-not $SkipVerify) {
    try {
        $SumsPath = Join-Path $Tmp "SHA256SUMS"
        Invoke-WebRequest -Uri "$Base/SHA256SUMS" -OutFile $SumsPath -UseBasicParsing
        $Sums = @{}
        foreach ($line in Get-Content $SumsPath) {
            $parts = $line -split '\s+', 2
            if ($parts.Count -eq 2) { $Sums[$parts[1].TrimStart('*')] = $parts[0] }
        }
    } catch {
        Write-Warning "No SHA256SUMS published for $Version - skipping checksum verification."
    }
}

function Install-Bin {
    param([string]$Name)

    $Archive = "${Name}-${Version}-${Target}.exe"
    $Download = Join-Path $Tmp $Archive
    $Dest = Join-Path $InstallDir "${Name}.exe"

    Write-Host "Downloading $Name $Version for $Target..."
    try {
        Invoke-WebRequest -Uri "$Base/$Archive" -OutFile $Download -UseBasicParsing
    } catch {
        throw @"
No prebuilt binary for $Target in release $Version.
See https://github.com/$Repo/releases/$Version for available assets, or build
from source with:
    cargo install --git https://github.com/$Repo ticketry-cli ticketry-mcp
"@
    }

    if ($Sums) {
        if (-not $Sums.ContainsKey($Archive)) {
            throw "$Archive is not listed in SHA256SUMS for $Version."
        }
        $Actual = (Get-FileHash $Download -Algorithm SHA256).Hash.ToLower()
        $Expected = $Sums[$Archive].ToLower()
        if ($Actual -ne $Expected) {
            throw "Checksum mismatch for ${Archive}:`n  expected: $Expected`n  actual:   $Actual"
        }
    }

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item $Download $Dest -Force
    Write-Host "  -> $Dest"
}

try {
    Install-Bin "ticketry"
    Install-Bin "ticketry-mcp"

    # Confirm the binary actually runs on this machine.
    $Exe = Join-Path $InstallDir "ticketry.exe"
    $Reported = & $Exe --version 2>$null
    if ($LASTEXITCODE -ne 0) {
        throw "Installed $Exe but it failed to run. Your platform may not be compatible with the $Target build."
    }

    Write-Host ""
    Write-Host "$Reported installed."
} finally {
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}

# ── Add to PATH ───────────────────────────────────────────────────────────────
$UserPath = [System.Environment]::GetEnvironmentVariable("PATH", "User")
if (($UserPath -split ';') -notcontains $InstallDir) {
    [System.Environment]::SetEnvironmentVariable("PATH", "$InstallDir;$UserPath", "User")
    Write-Host "Added $InstallDir to your user PATH (restart your terminal to apply)."
}

# ── Next steps ────────────────────────────────────────────────────────────────
$McpBin = Join-Path $InstallDir "ticketry-mcp.exe"
Write-Host ""
Write-Host "Next steps:"
Write-Host "  cd your-project"
Write-Host "  ticketry init          # set up ticketry in a git repository"
Write-Host "  ticketry new `"My first ticket`""
Write-Host "  ticketry list"
Write-Host ""
Write-Host "To wire the MCP server into an AI agent, run:"
Write-Host "  ticketry mcp-setup"
Write-Host ""
Write-Host "To upgrade later, run:"
Write-Host "  ticketry update"
Write-Host ""
Write-Host "Or add it manually to claude_desktop_config.json:"
Write-Host "  `"ticketry`": { `"command`": `"$($McpBin -replace '\\','\\')`" }"
