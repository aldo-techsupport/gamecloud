# CloudPlay - LAN Remote Desktop & Game Streaming

A custom-branded remote desktop and game streaming application built on top of RustDesk, optimized for LAN usage.

## Features

- 🖥️ Remote desktop control over LAN
- 🎮 Low-latency game streaming
- 📁 File transfer
- 🎤 Audio passthrough
- 🔒 Encrypted connections
- 🏠 LAN-only mode (no internet required)

## Quick Start

### Prerequisites (Install Once)

Run the setup script as Administrator:
```powershell
.\scripts\install-prerequisites.ps1
```

### Build

```powershell
.\scripts\build.ps1
```

### Install

After build completes, run the generated installer:
```
output\CloudPlay-Setup.exe
```

## Project Structure

```
gamingenjoy/
├── README.md                    # This file
├── BUILD.md                     # Detailed build instructions
├── scripts/
│   ├── install-prerequisites.ps1  # One-time setup script
│   ├── build.ps1                  # Main build script
│   └── branding.ps1              # Apply custom branding
├── installer/
│   └── cloudplay.iss             # Inno Setup installer script
├── config/
│   └── default.toml              # Default LAN configuration
└── src/                          # (Created after clone)
    └── rustdesk/                 # RustDesk source
```

## LAN Mode

CloudPlay is configured to work primarily on local network:
- Auto-discovers other CloudPlay instances on LAN
- No internet connection required
- Optional: self-hosted relay server for cross-network access

## Requirements

- Windows 10/11 (64-bit)
- 4GB RAM minimum
- DirectX 11 compatible GPU
