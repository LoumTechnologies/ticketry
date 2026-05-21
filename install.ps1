# One-liner install for ticketry on Windows.
# Usage: irm https://raw.githubusercontent.com/loumtech/ticketry/master/install.ps1 | iex
param(
    [string]$Version = "",
    [string]$InstallDir = "$env:LOCALAPPDATA\Programs\ticketry"
)

$ErrorActionPreference = "Stop"
$Repo = "loumtech/ticketry"
$BinName = "ticketry.exe"
$Target = "x86_64-pc-windows-msvc"

# Resolve latest tag
if ($Version -eq "") {
    $Release = Invoke-RestMethod "https://api.github.com/repos/$Repo/releases/latest"
    $Version = $Release.tag_name
}
if ($Version -eq "") {
    Write-Error "Could not determine latest release tag"
    exit 1
}

$Archive = "ticketry-$Version-$Target.exe"
$Url = "https://github.com/$Repo/releases/download/$Version/$Archive"

$Tmp = New-TemporaryFile | Split-Path
try {
    $DownloadPath = Join-Path $Tmp $Archive
    Write-Host "Downloading ticketry $Version for $Target..."
    Invoke-WebRequest -Uri $Url -OutFile $DownloadPath

    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    $Dest = Join-Path $InstallDir $BinName
    Copy-Item $DownloadPath $Dest -Force
    Write-Host "Installed ticketry $Version to $Dest"
} finally {
    Remove-Item -Recurse -Force $Tmp -ErrorAction SilentlyContinue
}

# Add to PATH for current session and user profile
$UserPath = [System.Environment]::GetEnvironmentVariable("PATH", "User")
if ($UserPath -notlike "*$InstallDir*") {
    [System.Environment]::SetEnvironmentVariable("PATH", "$InstallDir;$UserPath", "User")
    Write-Host "Added $InstallDir to your PATH (restart your shell to apply)"
}
