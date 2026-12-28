<div align="center">
  <h1>
    <img width="64" height="64" valign="middle" alt="Logo Rustmius" src="https://raw.githubusercontent.com/EduardoJGilA/Rustmius/master/packages/rustmius.svg" />&nbsp;&nbsp;Rustmius
  </h1>
  <p><strong>Fast, native, open-source SSH client and host manager built in pure Rust — no account required, no Electron/WebView overhead.</strong></p>
</div>

---

## ✨ Features

- **Native Pure-Rust SSH (`russh`)**: Supports SSH Agent (`SSH_AUTH_SOCK` & `~/.bitwarden-ssh-agent.sock`), private keys, password auth, jump hosts (`ProxyJump` & `-J`), and automatic remote OS detection with vector distro badges.
- **High-Performance Terminal (`alacritty_terminal`)**: Full 256-color/truecolor ANSI rendering, 24 built-in terminal color themes (Dracula, Tokyo Night, Nord, Catppuccin...), split screen, in-terminal search, floating quick-insert Snippets popover, direct Terminal ↔ SFTP switching, and native vector Unicode Braille rendering.
- **Local Terminal**: Open the shells of your own computer (PowerShell, CMD, Git Bash, WSL, zsh, bash, fish) in tabs next to your SSH sessions.
- **Host Manager & Discovery**: Grid and compact list views, collapsible host groups, drag-and-drop reordering, quick-connect bar (`ssh user@host -p 2222`), and one-click import from `~/.ssh/config`, CSV, or Termius ([tools/termius](tools/termius/README.md)).
- **Dual-Pane SFTP Browser**: Local ↔ Remote and Remote ↔ Remote transfers, drag-and-drop, progress bar with cancel, quick toolbar (transfer, new folder, hidden files, refresh), and 1-click open in terminal.
- **Port Forwarding & Snippets**: Saved local (`-L`), remote (`-R`), and dynamic SOCKS5 (`-D`) tunnels; reusable snippets (insert never auto-executes).
- **Encrypted Local Vault & Optional Sync**: Local vault encrypted at rest in `vault.enc` (**AES-256-GCM**) with key in the OS keyring (or master password fallback). Optional E2E-encrypted sync across devices via a private GitHub Gist (**AES-256-GCM + Argon2id**).
- **Android App (Kotlin + Jetpack Compose)**: Shares the exact same `rustmius-core` Rust engine — hosts, groups, terminal with touch gestures & text selection, SFTP, tunnels, snippets, biometrics, Material You, and Gist sync.
- **Light, Dark & System Themes + Multilingual UI**: Built-in English, Spanish, and French.

---

## 📦 Installation

Download the latest installers and binaries from [GitHub Releases](https://github.com/EduardoJGilA/Rustmius/releases):

- **Windows (x86_64):** Run `rustmius-windows-x86_64-setup.exe` (or use the portable `rustmius-windows-x86_64.exe`).
- **Android (Android 14+, arm64-v8a):** Download and install `rustmius-android-arm64.apk`.
- **macOS (Apple Silicon & Intel):** Download `rustmius-macos-aarch64.app.zip` (or `x86_64`) and move `Rustmius.app` to `/Applications`.
- **Linux (Debian / Ubuntu, x86_64 & ARM64):** Install the `.deb` package (`sudo dpkg -i rustmius_*.deb`) or run the standalone binary (`chmod +x rustmius-* && ./rustmius-*`).

---

## 🚀 Building from Source

### Windows / Linux / macOS (Cargo)

On Linux, ensure OpenGL / Wayland / X11 development libraries are installed (`libxkbcommon-dev`, `libwayland-dev`, `libgl1-mesa-dev`, `libx11-dev`, `libxcursor-dev`, `libxrandr-dev`, `libxi-dev`, `libssl-dev`).

```bash
git clone https://github.com/EduardoJGilA/Rustmius.git
cd Rustmius
cargo build --release
```

On macOS, you can build and install `Rustmius.app` directly into `/Applications`:

```bash
./packages/macos/install.sh
```

### Android

Requires JDK 17, Rust (`aarch64-linux-android` target), Android SDK platform `37.1`, and NDK `30.0.16248370`:

```bash
rustup target add aarch64-linux-android
./android/build-rust.sh
cd android && ./gradlew :app:assembleRelease
```

### Running Tests

```bash
cargo test --workspace
```

---

## ⌨️ Keyboard Shortcuts

| Action | macOS | Linux / Windows |
|---|---|---|
| Find a host or connect | `Cmd+K` or `Cmd+T` | `Ctrl+Shift+K` or `Ctrl+Shift+T` |
| Open a terminal of this computer | `Cmd+L` | `Ctrl+Shift+L` |
| Close the session | `Cmd+W` | `Ctrl+Shift+W` |
| Find text in the terminal | `Cmd+F` | `Ctrl+Shift+F` |
| Split the screen with another session, or undo it | `Cmd+D` | `Ctrl+Shift+D` |
| Go to a tab by position | `Cmd+1`…`Cmd+9` | `Ctrl+1`…`Ctrl+9` |
| Copy the selection | `Cmd+C` | `Ctrl+Shift+C` |
| Select and copy in programs that use the mouse (tmux, vim, htop) | `Shift`+drag | `Shift`+drag |

---

## 🏗️ Architecture

- `crates/rustmius-core/`: UI-independent shared Rust core for desktop and Android: async SSH (`russh` + `tokio`), SFTP, tunnels, terminal state (`alacritty_terminal`), encrypted local vault, `~/.ssh/config` / CSV / Termius importers, and Gist sync.
- `crates/rustmius-mobile/`: UniFFI Kotlin bindings to `rustmius-core`.
- `android/`: Native Android app (Kotlin, Jetpack Compose, Material 3).
- `src/core/`: Desktop-only local shells, serial, multiplayer, and IPC.
- `src/ui/`: Custom frameless native `egui` desktop interface with Inter typography and Tabler icons.
- `locales/`: Compile-time checked English, Spanish, and French localization tables (`en.yml`, `es.yml`, `fr.yml`).

## 🗺️ Roadmap & Contributing

- See [ROADMAP.md](ROADMAP.md) for completed milestones and upcoming Phase 2 features.
- See [CONTRIBUTING.md](CONTRIBUTING.md) if you'd like to contribute.

## 📄 License

Licensed under **AGPL-3.0-or-later**. See [LICENSE](LICENSE).
