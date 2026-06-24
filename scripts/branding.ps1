# ============================================================
# CloudPlay - Branding Script
# Applies custom branding to RustDesk source
# ============================================================

param(
    [Parameter(Mandatory=$true)]
    [string]$RustDeskDir
)

$ErrorActionPreference = "SilentlyContinue"

function Write-Step($msg) {
    Write-Host "  → $msg" -ForegroundColor Cyan
}

Write-Host "`n  Applying CloudPlay Branding..." -ForegroundColor Green

# ── App Identity ─────────────────────────────────────────────
$branding = @{
    "APP_NAME"         = "CloudPlay"
    "APP_NAME_LOWER"   = "cloudplay"
    "APP_NAME_UPPER"   = "CLOUDPLAY"
    "APP_DESC"         = "LAN Remote Desktop & Game Streaming"
    "APP_AUTHOR"       = "CloudPlay"
    "APP_URL"          = "https://github.com/cloudplay"
    "APP_ID"           = "com.cloudplay.app"
    "RENDEZVOUS_ADDR"  = "auto"  # LAN auto-discovery
}

Write-Step "App Name: $($branding.APP_NAME)"

# ── Replace in Cargo.toml ───────────────────────────────────
$cargoToml = Join-Path $RustDeskDir "Cargo.toml"
if (Test-Path $cargoToml) {
    $content = Get-Content $cargoToml -Raw
    $content = $content -replace 'name = "rustdesk"', "name = `"$($branding.APP_NAME_LOWER)`""
    $content = $content -replace 'description = ".*"', "description = `"$($branding.APP_DESC)`""
    Set-Content $cargoToml $content -Encoding UTF8
    Write-Step "Updated Cargo.toml"
}

# ── Replace in Flutter pubspec.yaml ─────────────────────────
$pubspec = Join-Path $RustDeskDir "flutter\pubspec.yaml"
if (Test-Path $pubspec) {
    $content = Get-Content $pubspec -Raw
    $content = $content -replace 'name: rustdesk', "name: $($branding.APP_NAME_LOWER)"
    $content = $content -replace 'description: RustDesk', "description: $($branding.APP_DESC)"
    $content = $content -replace 'version: \d+\.\d+\.\d+\+\d+', "version: 1.0.0+1"
    Set-Content $pubspec $content -Encoding UTF8
    Write-Step "Updated pubspec.yaml"
}

# ── Replace APP_NAME default in hbb_common config ──────────
$hbbConfig = Join-Path $RustDeskDir "libs\hbb_common\src\config.rs"
if (Test-Path $hbbConfig) {
    $content = Get-Content $hbbConfig -Raw
    $content = $content -replace 'pub static ref APP_NAME: RwLock<String> = RwLock::new\("RustDesk"\.to_owned\(\)\)', "pub static ref APP_NAME: RwLock<String> = RwLock::new(`"$($branding.APP_NAME)`".to_owned())"
    Set-Content $hbbConfig $content -Encoding UTF8
    Write-Step "Updated APP_NAME in hbb_common/config.rs"
}

# ── Replace app name in CLI help text (main.rs) ────────────
$mainRs = Join-Path $RustDeskDir "src\main.rs"
if (Test-Path $mainRs) {
    $content = Get-Content $mainRs -Raw
    $content = $content -replace '\.about\("RustDesk command line tool"\)', ".about(`"$($branding.APP_NAME) command line tool`")"
    Set-Content $mainRs $content -Encoding UTF8
    Write-Step "Updated CLI help text in main.rs"
}

# ── Update Windows app info ─────────────────────────────────
$rcFile = Join-Path $RustDeskDir "res\resource.rc"
if (Test-Path $rcFile) {
    $content = Get-Content $rcFile -Raw
    $content = $content -replace 'CompanyName=".*"', "CompanyName=`"$($branding.APP_AUTHOR)`""
    $content = $content -replace 'FileDescription=".*"', "FileDescription=`"$($branding.APP_DESC)`""
    $content = $content -replace 'ProductName=".*"', "ProductName=`"$($branding.APP_NAME)`""
    $content = $content -replace 'OriginalFilename=".*"', "OriginalFilename=`"$($branding.APP_NAME_LOWER).exe`""
    Set-Content $rcFile $content -Encoding UTF8
    Write-Step "Updated resource.rc"
}

# ── Default LAN Config ──────────────────────────────────────
$configContent = @"
# CloudPlay Default Configuration
# LAN-optimized settings

[network]
# Auto-discover on local network (no internet needed)
rendezvous_server = "auto"
relay_server = "auto"

[video]
# Hardware encoding preferred
codec_preferred = "h264"
quality = 80

[input]
# Enable all input methods
enable_keyboard = true
enable_mouse = true
enable_gamepad = true

[security]
# LAN mode - still encrypted but simplified auth
encryption = true
"@

$configDir = Join-Path $RustDeskDir "res"
if (Test-Path $configDir) {
    Set-Content (Join-Path $configDir "default.toml") $configContent -Encoding UTF8
    Write-Step "Created default LAN config"
}

Write-Host "`n  ✅ Branding applied successfully!`n" -ForegroundColor Green
