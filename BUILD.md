# Build Guide - CloudPlay

## System Requirements

- **OS:** Windows 10/11 (64-bit)
- **RAM:** 8GB minimum (16GB recommended)
- **Disk:** 10GB free space
- **GPU:** Any DirectX 11 compatible GPU

## Prerequisites

### 1. Visual Studio Build Tools

Download and install **Visual Studio 2022 Build Tools** (free):
- URL: https://visualstudio.microsoft.com/visual-cpp-build-tools/
- Select: **Desktop development with C++**
- Include: Windows 10/11 SDK, C++ CMake tools

### 2. Rust

Install Rust from: https://rustup.rs/
```powershell
# After install, verify:
rustc --version
cargo --version
```

### 3. Flutter (for GUI)

Install Flutter SDK:
```powershell
# Using chocolatey (install choco first if needed):
choco install flutter

# Or download from: https://docs.flutter.dev/get-started/install/windows
```

### 4. vcpkg (C++ dependency manager)

```powershell
git clone https://github.com/microsoft/vcpkg C:\vcpkg
cd C:\vcpkg
.\bootstrap-vcpkg.bat
setx VCPKG_ROOT "C:\vcpkg"
# Restart terminal after setx
```

### 5. Install C++ Libraries via vcpkg

```powershell
cd C:\vcpkg
.\vcpkg install libvpx:x64-windows-static libyuv:x64-windows-static opus:x64-windows-static aom:x64-windows-static
```

### 6. Git

Install Git: https://git-scm.com/download/win

## Build Steps

### Option A: Use Build Script (Recommended)

```powershell
.\scripts\build.ps1
```

### Option B: Manual Build

```powershell
# 1. Clone RustDesk
git clone --recurse-submodules https://github.com/rustdesk/rustdesk src\rustdesk

# 2. Enter directory
cd src\rustdesk

# 3. Build release
cargo build --release

# 4. The binary will be at:
# target\release\rustdesk.exe
```

### Option C: Flutter GUI Build

```powershell
cd src\rustdesk\flutter
flutter pub get
flutter build windows --release
```

## Create Installer

After building, use Inno Setup to create the installer:

1. Download Inno Setup: https://jrsoftware.org/isinfo.php
2. Open `installer\cloudplay.iss`
3. Click Build → Compile
4. Installer will be in `output\` folder

## Troubleshooting

### "vcpkg not found"
Make sure `VCPKG_ROOT` environment variable is set and terminal is restarted.

### "linker error"
Ensure Visual Studio C++ Build Tools are installed with Windows SDK.

### "flutter not found"
Add Flutter to PATH or use full path.

## LAN Configuration

CloudPlay defaults to LAN mode. To configure:

Edit `%APPDATA%\CloudPlay\config.toml`:
```toml
[network]
rendezvous_server = "auto"  # Auto-discover on LAN
relay_server = "auto"
nat_type = "unknown"
```

For self-hosted relay (cross-network):
```toml
[network]
rendezvous_server = "your-server-ip"
relay_server = "your-server-ip"
```
