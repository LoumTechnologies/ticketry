# Install ticketry (CLI) and ticketry-mcp (MCP server) on Windows.
#
# Usage:
#   irm https://raw.githubusercontent.com/loumtech/ticketry/master/install.ps1 | iex
#
# Install a specific version:
#   $env:VERSION = "v0.2.0"; irm ... | iex
#
# Override install directory:
#   & { $InstallDir = "C:\Tools"; irm ... | iex }
param(
    [string]$Version    = $env:VERSION,
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\ticketry"
)

$ErrorActionPreference = "Stop"
$Repo   = "loumtech/ticketry"
$Target = "x86_64-pc-windows-msvc"

# ── Resolve version ──────────────────────────────────────────────────────────
if (-not $Version) {
    $Release = Invoke-RestMethod "https://api.github.com/repos/$Repo/releases/latest"
    $Version = $Release.tag_name
}
if (-not $Version) {
    Write-Error "Could not determine latest release tag."
    exit 1
}

# ── Download and install ─────────────────────────────────────────────────────
$Tmp = [System.IO.Path]::GetTempPath() + [System.IO.Path]::GetRandomFileName()
New-Item -ItemType Directory -Path $Tmp | Out-Null

function Install-Bin {
    param([string]$Name)

    $Archive = "${Name}-${Version}-${Target}.exe"
    $Url     = "https://github.com/$Repo/releases/download/$Version/$Archive"
    $Dest    = Join-Path $InstallDir "${Name}.exe"

    Write-Host "Downloading $Name $Version for $Target..."
    Invoke-WebRequest -Uri $Url -OutFile (Join-Path $Tmp $Archive)

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Copy-Item (Join-Path $Tmp $Archive) $Dest -Force
    Write-Host "  -> $Dest"
}

try {
    Install-Bin "ticketry"
    Install-Bin "ticketry-mcp"

    Write-Host ""
    Write-Host "ticketry $Version installed."
} finally {
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}

# ── Add to PATH ───────────────────────────────────────────────────────────────
$UserPath = [System.Environment]::GetEnvironmentVariable("PATH", "User")
if ($UserPath -notlike "*$InstallDir*") {
    [System.Environment]::SetEnvironmentVariable("PATH", "$InstallDir;$UserPath", "User")
    Write-Host "Added $InstallDir to your user PATH (restart your terminal to apply)."
}

# ── MCP setup hint ────────────────────────────────────────────────────────────
$McpBin = Join-Path $InstallDir "ticketry-mcp.exe"
Write-Host ""
Write-Host "To use the MCP server with Claude Desktop, add to claude_desktop_config.json:"
Write-Host "  `"ticketry`": { `"command`": `"$McpBin`" }"
