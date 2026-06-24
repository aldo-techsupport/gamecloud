# ============================================================
# CloudPlay - Quick Start (One-Click Setup)
# Run this to install prerequisites + build everything
# ============================================================
#
# Usage:
#   Right-click → Run with PowerShell (as Administrator)
#
# Or in PowerShell (Admin):
#   .\QUICKSTART.ps1

Write-Host @"

  ╔═══════════════════════════════════════════════════╗
  ║                                                   ║
  ║         ☁️  CloudPlay - Quick Setup  ☁️            ║
  ║                                                   ║
  ║    LAN Remote Desktop & Game Streaming            ║
  ║                                                   ║
  ╚═══════════════════════════════════════════════════╝

"@ -ForegroundColor Cyan

$projectRoot = $PSScriptRoot

# Step 1: Install Prerequisites
Write-Host "`n📦 Step 1/3: Installing Prerequisites..." -ForegroundColor Yellow
Write-Host "This will install: Git, Rust, Flutter, vcpkg, C++ Build Tools" -ForegroundColor White
Write-Host "This may take 10-30 minutes depending on your internet speed.`n" -ForegroundColor Gray

$installScript = Join-Path $projectRoot "scripts\install-prerequisites.ps1"
if (Test-Path $installScript) {
    & $installScript
} else {
    Write-Host "ERROR: install-prerequisites.ps1 not found!" -ForegroundColor Red
    exit 1
}

# Step 2: Clone and Build
Write-Host "`n🔨 Step 2/3: Building CloudPlay..." -ForegroundColor Yellow
Write-Host "This will clone RustDesk, apply branding, and compile.`n" -ForegroundColor Gray

$buildScript = Join-Path $projectRoot "scripts\build.ps1"
if (Test-Path $buildScript) {
    & $buildScript -Release
} else {
    Write-Host "ERROR: build.ps1 not found!" -ForegroundColor Red
    exit 1
}

# Step 3: Create Installer
Write-Host "`n📦 Step 3/3: Creating Installer..." -ForegroundColor Yellow

$innoSetup = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
$issFile = Join-Path $projectRoot "installer\cloudplay.iss"

if (Test-Path $innoSetup) {
    & $innoSetup $issFile
    Write-Host "`n✅ Installer created in: output\" -ForegroundColor Green
} else {
    Write-Host "`nInno Setup not found. To create installer:" -ForegroundColor Yellow
    Write-Host "1. Download: https://jrsoftware.org/isinfo.php" -ForegroundColor White
    Write-Host "2. Install Inno Setup" -ForegroundColor White
    Write-Host "3. Open: installer\cloudplay.iss" -ForegroundColor White
    Write-Host "4. Click Build → Compile" -ForegroundColor White
}

# Done
Write-Host @"

  ╔═══════════════════════════════════════════════════╗
  ║                                                   ║
  ║         ✅ CloudPlay Setup Complete!              ║
  ║                                                   ║
  ╠═══════════════════════════════════════════════════╣
  ║                                                   ║
  ║  Your app is ready at:                            ║
  ║  → output\CloudPlay.exe                           ║
  ║  → output\CloudPlay-Setup.exe (installer)         ║
  ║                                                   ║
  ║  LAN Mode: Auto-discovery enabled                 ║
  ║  No internet required!                            ║
  ║                                                   ║
  ╚═══════════════════════════════════════════════════╝

"@ -ForegroundColor Green

Write-Host "Press any key to exit..."
$null = $Host.UI.RawUI.ReadKey("NoEcho,IncludeKeyDown")
