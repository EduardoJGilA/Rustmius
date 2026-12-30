# Rustmius Roadmap

Rustmius aims to be a fast, native, open-source SSH client and server management tool written in pure Rust — with **no account requirement**, minimal RAM footprint, and full local control over your data.

## Vision

1. **Phase 1: Core Termius Parity (Open Source & Account-Free)** — *Completed*
   Build a faithful, rock-solid replacement for Termius across Windows, macOS, Linux (x86_64 & ARM64), and Android, with zero mandatory cloud accounts and no plaintext secrets on disk.
2. **Phase 2: Built-in DevOps & Server Management** — *Next*
   Expand beyond a classic SSH client with lightweight, agentless graphical tools to inspect and manage servers directly from Rustmius.

---

## Phase 1: Core SSH Client Parity (Completed)

- [x] Native pure-Rust SSH client (`russh`) with SSH Agent, Keychain, private key, and password authentication
- [x] Jump hosts (`ProxyJump`, saved host hops, `-J` quick connect, per-hop host key verification & cycle detection)
- [x] Encrypted local vault at rest (`vault.enc`, AES-256-GCM) with OS keyring integration and master-password fallback
- [x] High-performance terminal (`alacritty_terminal`) with 24 color themes, split screen, search, floating Snippets popover, scroll-to-bottom, and Braille rendering
- [x] Host Manager with grid & compact list views, collapsible groups, drag-and-drop reordering, quick-connect, and `~/.ssh/config` / CSV / Termius import
- [x] Dual-pane SFTP file browser & transfer manager with direct Terminal ↔ SFTP switching
- [x] Port forwarding: local (`-L`), remote (`-R`), and dynamic SOCKS5 (`-D`) tunnels
- [x] Snippets library (insert never auto-executes)
- [x] Connection & activity Logs view
- [x] Optional E2E-encrypted sync via private GitHub Gist (AES-256-GCM + Argon2id)
- [x] Shared `rustmius-core` crate + native Android app (Kotlin + Jetpack Compose, Android 14+)
- [x] Automated GitHub Releases for Windows (`.exe` + installer), Android (signed `.apk`), macOS (`.app.zip`), and Linux (x86_64 & ARM64 `.deb`)
- [x] Light, dark, and system themes + English, Spanish, and French localization

---

## Completed Extensions & Phase 2: DevOps & Server Management

- [x] Global Quick Command Palette (`Ctrl+Shift+K` / `Cmd+K`) to jump to any host, snippet, tunnel, or view from anywhere in the app
- [x] Sync with a random 256-bit key (`rmk1:...`) shared via native QR code
- [x] Local terminal: the shells of your own computer (PowerShell, CMD, Git Bash, WSL, zsh, bash, fish) in tabs, without SSH
- [x] Per-host terminal theme and font size overrides
- [x] **Resource Monitoring UI**: Agentless real-time graphical overview of CPU, RAM, disk, uptime, and network usage directly alongside any SSH session
- [x] **Docker & Systemd Management**: Inspect running/stopped containers and services with one-click start/stop/restart
- [x] **Quick Server Actions**: Top CPU/RAM processes and open listening ports without typing repetitive commands
- [x] **SFTP Power Features (v3.5.0)**: Editable path bar (`Ctrl+L`), smart breadcrumb collapsing, per-host & local folder bookmarks, image gallery preview with zoom, quick text/code editor, OS drag-and-drop uploads, resizable split divider, expandable transfer queue, keyboard shortcuts, and "Open terminal here" (`cd`)

---

## Non-Goals

- Requiring a proprietary cloud account or vendor lock-in.
- Shipping a heavy Electron / WebView runtime on desktop.
- Getting in the way of a fast, keyboard-first terminal.
