# Install the Windows Explorer ticketry property handler (per-user helper).
# Run from an elevated PowerShell session when registering for all users.
param(
    [string]$BuildDir = "$PSScriptRoot\build",
    [switch]$Unregister
)

$ErrorActionPreference = "Stop"

$DllName = "TicketryPropertyHandler.dll"
$DllPath = Join-Path $BuildDir "bin\$DllName"

if (-not (Test-Path $DllPath)) {
    $DllPath = Join-Path $BuildDir "bin\Release\$DllName"
}

if (-not $Unregister -and -not (Test-Path $DllPath)) {
    Write-Error @"
Property handler DLL not found. Build it first on Windows:

  cargo install --path crates/ticketry-meta-cli
  cd integrations/windows-explorer
  cmake -B build -A x64
  cmake --build build --config Release
"@
}

if ($Unregister) {
    if (-not (Test-Path $DllPath)) {
        Write-Error "Cannot unregister: DLL not found at $DllPath"
    }
    & regsvr32 /u /s $DllPath
    Write-Host "Unregistered $DllName"
    exit 0
}

& regsvr32 /s $DllPath
Write-Host "Registered $DllPath"
Write-Host ""
Write-Host "Ensure ticketry-meta-cli.exe is on PATH (or set TICKETRY_META_CLI):"
Write-Host "  cargo install --path crates/ticketry-meta-cli"
Write-Host ""
Write-Host "Restart Explorer or open a new File Explorer window to load properties."
Write-Host "In Details view, add columns: Subject, Author, Comment, Keywords."