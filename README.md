<div align="center">
  <img src="https://cdn.iconscout.com/icon/free/png-512/free-terminal-icon-svg-download-png-7523117.png" width="96" height="96" alt="Terminal icon">
  <h1>pimpt</h1>
  <p>Interactive setup assistant for Windows Terminal and PowerShell.</p>
  <p>
    <a href="https://github.com/M0x37/pimpt/actions/workflows/ci.yml"><img src="https://github.com/M0x37/pimpt/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-ISC-blue.svg" alt="license"></a>
  </p>
</div>

## Overview

`pimpt` guides you through configuring Windows Terminal. Settings are collected, shown in a summary, and only written after you confirm them. It can also enable useful PowerShell features and install common programs through `winget`.

This repository now ships a Rust binary with a ratatui-based TUI.

## Features

### Windows Terminal settings

- Transparency and acrylic effect
- Background color presets or custom hex value
- Local background image
- Font and font size, including automatic installation of supported fonts
- Cursor shape, color scheme, launch mode, app theme, tab layout/width
- Profile icon, custom tab title, starting directory
- Copy on select, close confirmation, focus follows mouse, trimmed paste

### PowerShell features

Features are added to the current user's profile in marked blocks:

- Terminal-Icons + Hack Nerd Font Mono
- PSReadLine history preview
- Lazy Git (`lg`)
- Smart `cd` / `cdi`
- Tree-style `ls`
- Useful PowerShell aliases
- Hide PowerShell startup banner

### Program installer

Programs installable through `winget`: Git, Python, Node.js, Visual Studio Code, Docker Desktop.

## Requirements

- Windows 10 or later
- Windows Terminal: Stable, Preview, or Canary
- PowerShell for PowerShell features
- `winget` for program installation

## Install / build

```powershell
cargo install --path .
```

Or build a release binary:

```powershell
cargo build --release
# target/release/pimpt.exe
```

## Usage

```text
pimpt                          Start the interactive assistant
pimpt --apply <path>           Apply settings non-interactively from a JSON config file
pimpt --dry-run <path>         Preview changes from a JSON config file without writing
pimpt config export <path>     Export the current configuration to a JSON file
pimpt config import <path>     Import a configuration from a JSON file
pimpt --help                   Show help
pimpt --version                Show the installed version
```

Config format is compatible with existing files:

```json
{
  "answers": {
    "background": "#2E3440",
    "transparency": "80",
    "fontFace": "Cascadia Code",
    "historyPreview": true,
    "lazyGit": true
  }
}
```

## Safety and recovery

- `settings.json` is handled as JSONC; comments/formatting are preserved where possible.
- A backup is created before writes.
- Backups can be restored from the TUI `Other` area.
- No settings are applied without confirmation in interactive mode.

## Development

```powershell
cargo fmt --check
cargo clippy -- -D warnings
cargo test
cargo build --release
```

## License

[ISC License](LICENSE).

The header icon is a free asset from [IconScout](https://iconscout.com), published by [Widyatmoko P.Y](https://iconscout.com/contributors/widyatmoko): [Terminal icon](https://iconscout.com/free-icon/terminal-9243450).
