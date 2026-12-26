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

## Next Up (Short-Term Polish)

- [ ] Global Quick Command Palette (`Ctrl+K`) to jump to any host, snippet, or tunnel from anywhere in the app
- [ ] Sync with a random 256-bit key shared via QR code (stronger than deriving solely from a master password)
- [ ] Per-host terminal theme and font overrides

---

## Phase 2: DevOps & Server Management

Agentless server management over the existing SSH connection:

- [ ] **Resource Monitoring UI**: Real-time graphical overview of CPU, RAM, disk, and network usage directly inside a session.
- [ ] **Docker & Systemd Management**: Inspect running/stopped containers and services, view logs, and start/stop/restart in one click.
- [ ] **Quick Server Actions**: Disk usage breakdown, open ports, and active processes without typing repetitive commands.

---

## Non-Goals

- Requiring a proprietary cloud account or vendor lock-in.
- Shipping a heavy Electron / WebView runtime on desktop.
- Getting in the way of a fast, keyboard-first terminal.
