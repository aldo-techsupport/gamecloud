# ============================================================
# CloudPlay - Main Build Script
# Clones RustDesk, applies branding, and builds the project
# ============================================================

param(
    [switch]$SkipClone,
    [switch]$SkipBranding,
    [switch]$Release,
    [string]$BuildMode = "release"
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$ProjectRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$SrcDir = Join-Path $ProjectRoot "src"
$RustDeskDir = Join-Path $SrcDir "rustdesk"
$FlutterDir = Join-Path $RustDeskDir "flutter"
$OutputDir = Join-Path $ProjectRoot "output"

function Write-Step($msg) {
    Write-Host "`n========================================" -ForegroundColor Cyan
    Write-Host " $msg" -ForegroundColor Cyan
    Write-Host "========================================`n" -ForegroundColor Cyan
}

function Test-Command($cmd) {
    try { Get-Command $cmd -ErrorAction Stop; return $true }
    catch { return $false }
}

# ── Pre-flight checks ───────────────────────────────────────
Write-Host @"

  ╔═══════════════════════════════════════════╗
  ║        CloudPlay - Build System           ║
  ╚═══════════════════════════════════════════╝

"@ -ForegroundColor Green

Write-Step "Pre-flight Checks"

$checks = @(
    @{ Name = "git";    Cmd = "git --version" },
    @{ Name = "rustc";  Cmd = "rustc --version" },
    @{ Name = "cargo";  Cmd = "cargo --version" },
    @{ Name = "cmake";  Cmd = "cmake --version" }
)

foreach ($check in $checks) {
    if (Test-Command $check.Name) {
        $ver = Invoke-Expression $check.Cmd 2>&1 | Select-Object -First 1
        Write-Host "  ✅ $($check.Name): $ver" -ForegroundColor Green
    } else {
        Write-Host "  ❌ $($check.Name): NOT FOUND" -ForegroundColor Red
        Write-Host "     Run: .\scripts\install-prerequisites.ps1" -ForegroundColor Yellow
        exit 1
    }
}

# Check VCPKG_ROOT
if (-not $env:VCPKG_ROOT) {
    Write-Host "  ❌ VCPKG_ROOT: NOT SET" -ForegroundColor Red
    Write-Host "     Set it: setx VCPKG_ROOT `"C:\vcpkg`"" -ForegroundColor Yellow
    exit 1
} else {
    Write-Host "  ✅ VCPKG_ROOT: $env:VCPKG_ROOT" -ForegroundColor Green
}

# ── 1. Clone RustDesk ───────────────────────────────────────
if (-not $SkipClone) {
    Write-Step "Cloning RustDesk Repository"
    
    if (Test-Path $RustDeskDir) {
        Write-Host "RustDesk directory already exists, updating..." -ForegroundColor Yellow
        Push-Location $RustDeskDir
        git pull
        git submodule update --init --recursive
        Pop-Location
    } else {
        New-Item -ItemType Directory -Force -Path $SrcDir | Out-Null
        Write-Host "Cloning RustDesk (this may take a few minutes)..." -ForegroundColor Yellow
        git clone --recurse-submodules https://github.com/rustdesk/rustdesk $RustDeskDir
        Write-Host "Clone complete." -ForegroundColor Green
    }
}

# ── 2. Apply Branding ───────────────────────────────────────
if (-not $SkipBranding) {
    Write-Step "Applying CloudPlay Branding"
    
    $brandingScript = Join-Path $ProjectRoot "scripts\branding.ps1"
    if (Test-Path $brandingScript) {
        & $brandingScript -RustDeskDir $RustDeskDir
    } else {
        Write-Host "Branding script not found, skipping..." -ForegroundColor Yellow
    }
}

# ── 3. Build Rust (Core) ───────────────────────────────────
Write-Step "Building Rust Core (this will take a while...)"

Push-Location $RustDeskDir

$buildArgs = @("build")
if ($BuildMode -eq "release") {
    $buildArgs += "--release"
}

Write-Host "Running: cargo $($buildArgs -join ' ')" -ForegroundColor Yellow
& cargo @buildArgs

if ($LASTEXITCODE -ne 0) {
    Write-Host "Rust build failed!" -ForegroundColor Red
    Pop-Location
    exit 1
}

Write-Host "Rust core build complete." -ForegroundColor Green
Pop-Location

# ── 4. Build Flutter GUI ────────────────────────────────────
Write-Step "Building Flutter GUI"

if (Test-Command "flutter") {
    Push-Location $FlutterDir
    
    Write-Host "Getting Flutter dependencies..." -ForegroundColor Yellow
    flutter pub get
    
    Write-Host "Building Windows app..." -ForegroundColor Yellow
    flutter build windows --$BuildMode
    
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Flutter build failed!" -ForegroundColor Red
        Pop-Location
        exit 1
    }
    
    Write-Host "Flutter GUI build complete." -ForegroundColor Green
    Pop-Location
} else {
    Write-Host "Flutter not found, skipping GUI build." -ForegroundColor Yellow
    Write-Host "You can still use the Sciter-based GUI (legacy)." -ForegroundColor Yellow
}

# ── 5. Copy to Output ──────────────────────────────────────
Write-Step "Preparing Output"

New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null

$releaseDir = if ($BuildMode -eq "release") { "release" } else { "debug" }
$binaryDir = Join-Path $RustDeskDir "target\$releaseDir"

# Copy main executable (name comes from Cargo.toml package name)
$cargoToml = Join-Path $RustDeskDir "Cargo.toml"
$pkgName = "cloudplay"
if (Test-Path $cargoToml) {
    $match = Select-String -Path $cargoToml -Pattern '^\s*name\s*=\s*"([^"]+)"' | Select-Object -First 1
    if ($match -and $match.Matches[0].Groups[1].Value) {
        $pkgName = $match.Matches[0].Groups[1].Value
    }
}
$exePath = Join-Path $binaryDir "$pkgName.exe"
if (-not (Test-Path $exePath)) {
    $exePath = Join-Path $binaryDir "rustdesk.exe"
}
if (Test-Path $exePath) {
    Copy-Item $exePath (Join-Path $OutputDir "CloudPlay.exe") -Force
    Write-Host "✅ CloudPlay.exe copied to output/" -ForegroundColor Green
} else {
    Write-Host "❌ Binary not found at: $exePath" -ForegroundColor Red
}

# ── 5a. Download & copy sciter.dll (required for Sciter UI) ─
Write-Host "  Checking sciter.dll..." -ForegroundColor Yellow
$sciterDll = Join-Path $OutputDir "sciter.dll"
if (-not (Test-Path $sciterDll)) {
    Write-Host "  Downloading sciter.dll from Sciter SDK..." -ForegroundColor Yellow
    try {
        $sciterUrl = "https://raw.githubusercontent.com/c-smile/sciter-sdk/master/bin.win/x64/sciter.dll"
        Invoke-WebRequest -Uri $sciterUrl -OutFile $sciterDll -ErrorAction Stop
        Write-Host "✅ sciter.dll downloaded" -ForegroundColor Green
    } catch {
        Write-Host "⚠️  Failed to download sciter.dll: $_" -ForegroundColor Red
        Write-Host "   Download manually from: https://sciter.com/download/" -ForegroundColor Yellow
    }
} else {
    Write-Host "✅ sciter.dll already exists" -ForegroundColor Green
}

# ── 5b. Copy Sciter UI files to output/src/ui/ ─────────────
$uiSrcDir = Join-Path $RustDeskDir "src\ui"
$uiDestDir = Join-Path $OutputDir "src\ui"
if (Test-Path $uiSrcDir) {
    New-Item -ItemType Directory -Force -Path $uiDestDir | Out-Null
    Copy-Item "$uiSrcDir\*" $uiDestDir -Recurse -Force
    Write-Host "✅ Sciter UI files copied to output/src/ui/" -ForegroundColor Green
} else {
    Write-Host "⚠️  UI source directory not found: $uiSrcDir" -ForegroundColor Yellow
}

# Copy librustdesk.dll
$libDll = Join-Path $binaryDir "librustdesk.dll"
if (Test-Path $libDll) {
    Copy-Item $libDll $OutputDir -Force
    Write-Host "✅ librustdesk.dll copied" -ForegroundColor Green
}

# Copy other binaries (naming.exe, service.exe)
foreach ($bin in @("naming.exe", "service.exe")) {
    $binPath = Join-Path $binaryDir $bin
    if (Test-Path $binPath) {
        Copy-Item $binPath $OutputDir -Force
        Write-Host "✅ $bin copied" -ForegroundColor Green
    }
}

# Copy res/ directory for icons and resources
$resSrcDir = Join-Path $RustDeskDir "res"
if (Test-Path $resSrcDir) {
    $resDestDir = Join-Path $OutputDir "res"
    New-Item -ItemType Directory -Force -Path $resDestDir | Out-Null
    Copy-Item "$resSrcDir\*" $resDestDir -Recurse -Force
    Write-Host "✅ Resources copied to output/res/" -ForegroundColor Green
}

# Copy Flutter build if exists
$flutterExe = Join-Path $FlutterDir "build\windows\x64\runner\Release\rustdesk.exe"
if (Test-Path $flutterExe) {
    Copy-Item $flutterExe (Join-Path $OutputDir "CloudPlay-Flutter.exe") -Force
    Write-Host "✅ CloudPlay-Flutter.exe copied to output/" -ForegroundColor Green
    
    # Copy Flutter DLLs
    $flutterDllDir = Join-Path $FlutterDir "build\windows\x64\runner\Release"
    $dlls = Get-ChildItem $flutterDllDir -Filter "*.dll" -ErrorAction SilentlyContinue
    foreach ($dll in $dlls) {
        Copy-Item $dll.FullName $OutputDir -Force
    }
    Write-Host "✅ Flutter DLLs copied" -ForegroundColor Green
}

# ── Done ────────────────────────────────────────────────────
Write-Host @"

  ╔═══════════════════════════════════════════╗
  ║        ✅ Build Complete!                 ║
  ╠═══════════════════════════════════════════╣
  ║  Output: $OutputDir
  ║                                           ║
  ║  Next steps:                              ║
  ║  1. Test: .\output\CloudPlay.exe          ║
  ║  2. Create installer with Inno Setup      ║
  ║     Open: installer\cloudplay.iss          ║
  ╚═══════════════════════════════════════════╝

"@ -ForegroundColor Green

# Show output contents
Write-Host "Output files:" -ForegroundColor Cyan
Get-ChildItem $OutputDir | Format-Table Name, Length, LastWriteTime -AutoSize
