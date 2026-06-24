# ============================================================
# CloudPlay - Install Prerequisites
# Run this script as Administrator once before building
# ============================================================

param(
    [switch]$SkipChoco,
    [switch]$SkipRust,
    [switch]$SkipFlutter,
    [switch]$SkipVcpkg,
    [switch]$SkipVS
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

function Write-Step($msg) {
    Write-Host "`n========================================" -ForegroundColor Cyan
    Write-Host " $msg" -ForegroundColor Cyan
    Write-Host "========================================`n" -ForegroundColor Cyan
}

function Test-Command($cmd) {
    try { Get-Command $cmd -ErrorAction Stop; return $true }
    catch { return $false }
}

# Check Admin
$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "ERROR: This script must be run as Administrator!" -ForegroundColor Red
    Write-Host "Right-click PowerShell and select 'Run as Administrator'" -ForegroundColor Yellow
    exit 1
}

Write-Host @"

  ╔═══════════════════════════════════════════╗
  ║     CloudPlay - Prerequisites Installer   ║
  ╚═══════════════════════════════════════════╝

"@ -ForegroundColor Green

# ── 1. Chocolatey ───────────────────────────────────────────
if (-not $SkipChoco) {
    Write-Step "Installing Chocolatey"
    if (Test-Command "choco") {
        Write-Host "Chocolatey already installed." -ForegroundColor Green
    } else {
        Set-ExecutionPolicy Bypass -Scope Process -Force
        [System.Net.ServicePointManager]::SecurityProtocol = [System.Net.ServicePointManager]::SecurityProtocol -bor 3072
        Invoke-Expression ((New-Object System.Net.WebClient).DownloadString('https://community.chocolatey.org/install.ps1'))
        Write-Host "Chocolatey installed successfully." -ForegroundColor Green
    }
    # Refresh PATH
    $env:Path = [System.Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [System.Environment]::GetEnvironmentVariable("Path", "User")
}

# ── 2. Git ──────────────────────────────────────────────────
Write-Step "Checking Git"
if (Test-Command "git") {
    Write-Host "Git already installed: $(git --version)" -ForegroundColor Green
} else {
    Write-Host "Installing Git..." -ForegroundColor Yellow
    choco install git -y --no-progress
    Write-Host "Git installed." -ForegroundColor Green
}

# ── 3. Visual Studio Build Tools ────────────────────────────
if (-not $SkipVS) {
    Write-Step "Checking Visual Studio Build Tools"
    $vsWhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vsWhere) {
        $vsPath = & $vsWhere -latest -property installationPath
        if ($vsPath) {
            Write-Host "Visual Studio found at: $vsPath" -ForegroundColor Green
        }
    } else {
        Write-Host "Installing Visual Studio 2022 Build Tools..." -ForegroundColor Yellow
        Write-Host "This will take several minutes..." -ForegroundColor Yellow
        choco install visualstudio2022buildtools -y --no-progress --params "'--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended'"
        Write-Host "Visual Studio Build Tools installed." -ForegroundColor Green
    }
}

# ── 4. Rust ─────────────────────────────────────────────────
if (-not $SkipRust) {
    Write-Step "Checking Rust"
    if (Test-Command "rustc") {
        Write-Host "Rust already installed: $(rustc --version)" -ForegroundColor Green
    } else {
        Write-Host "Installing Rust..." -ForegroundColor Yellow
        choco install rustup.install -y --no-progress
        $env:Path = [System.Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [System.Environment]::GetEnvironmentVariable("Path", "User")
        Write-Host "Rust installed: $(rustc --version)" -ForegroundColor Green
    }
}

# ── 5. Flutter ──────────────────────────────────────────────
if (-not $SkipFlutter) {
    Write-Step "Checking Flutter"
    if (Test-Command "flutter") {
        Write-Host "Flutter already installed." -ForegroundColor Green
    } else {
        Write-Host "Installing Flutter SDK..." -ForegroundColor Yellow
        choco install flutter -y --no-progress
        Write-Host "Flutter installed." -ForegroundColor Green
    }
}

# ── 6. vcpkg ────────────────────────────────────────────────
if (-not $SkipVcpkg) {
    Write-Step "Setting up vcpkg"
    $vcpkgRoot = "C:\vcpkg"
    
    if (Test-Path "$vcpkgRoot\vcpkg.exe") {
        Write-Host "vcpkg already installed at $vcpkgRoot" -ForegroundColor Green
    } else {
        Write-Host "Cloning vcpkg..." -ForegroundColor Yellow
        git clone https://github.com/microsoft/vcpkg $vcpkgRoot
        Push-Location $vcpkgRoot
        .\bootstrap-vcpkg.bat
        Pop-Location
        Write-Host "vcpkg installed." -ForegroundColor Green
    }
    
    # Set environment variable
    [System.Environment]::SetEnvironmentVariable("VCPKG_ROOT", $vcpkgRoot, "User")
    $env:VCPKG_ROOT = $vcpkgRoot
    Write-Host "VCPKG_ROOT set to: $vcpkgRoot" -ForegroundColor Green
    
    # Install dependencies
    Write-Step "Installing C++ Libraries (this may take a while...)"
    & "$vcpkgRoot\vcpkg.exe" install libvpx:x64-windows-static libyuv:x64-windows-static opus:x64-windows-static aom:x64-windows-static
    Write-Host "C++ libraries installed." -ForegroundColor Green
}

# ── 7. CMake & Ninja ────────────────────────────────────────
Write-Step "Checking CMake & Ninja"
if (-not (Test-Command "cmake")) {
    choco install cmake -y --no-progress
}
if (-not (Test-Command "ninja")) {
    choco install ninja -y --no-progress
}
Write-Host "CMake: $(cmake --version | Select-Object -First 1)" -ForegroundColor Green
Write-Host "Ninja: $(ninja --version)" -ForegroundColor Green

# ── 8. NASM & YASM (for codec builds) ───────────────────────
Write-Step "Checking NASM & YASM"
if (-not (Test-Command "nasm")) {
    choco install nasm -y --no-progress
}
if (-not (Test-Command "yasm")) {
    choco install yasm -y --no-progress
}

# ── Done ────────────────────────────────────────────────────
Write-Host @"

  ╔═══════════════════════════════════════════╗
  ║     ✅ All Prerequisites Installed!       ║
  ╠═══════════════════════════════════════════╣
  ║  Next step:                               ║
  ║  Run: .\scripts\build.ps1                 ║
  ╚═══════════════════════════════════════════╝

"@ -ForegroundColor Green

Write-Host "Installed components:" -ForegroundColor Cyan
Write-Host "  - Git:        $(git --version)" -ForegroundColor White
Write-Host "  - Rust:       $(rustc --version)" -ForegroundColor White
Write-Host "  - Cargo:      $(cargo --version)" -ForegroundColor White
try { Write-Host "  - Flutter:    $(flutter --version 2>&1 | Select-Object -First 1)" -ForegroundColor White } catch { Write-Host "  - Flutter:    (restart terminal)" -ForegroundColor Yellow }
Write-Host "  - vcpkg:      $vcpkgRoot" -ForegroundColor White
Write-Host "  - VCPKG_ROOT: $env:VCPKG_ROOT" -ForegroundColor White
