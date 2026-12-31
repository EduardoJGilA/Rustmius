//! Shells of this computer, shown in a terminal tab without any SSH connection.
//!
//! A local shell speaks the same commands and events as an SSH session, so search, splitting,
//! snippets and sharing work on it unchanged.

use crate::core::ssh::{SshCommand, SshEvent, SshSession};
use anyhow::{Context, Result};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use rustmius_core::repaint::Repaint;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc as std_mpsc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

const EVENT_CAPACITY: usize = 256;
/// How long the last output may take to arrive once the shell has ended. A program left in the
/// background can keep the terminal open for as long as it likes.
const LAST_OUTPUT_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalShell {
    pub name: String,
    pub program: PathBuf,
    args: Vec<String>,
}

impl LocalShell {
    fn new(name: &str, program: PathBuf, args: &[&str]) -> Self {
        Self {
            name: name.to_owned(),
            program,
            args: args.iter().map(|a| (*a).to_owned()).collect(),
        }
    }

    /// What the settings keep to find this shell again.
    pub fn id(&self) -> String {
        self.program.to_string_lossy().into_owned()
    }

    fn command(&self, dir: Option<PathBuf>) -> CommandBuilder {
        let mut cmd = CommandBuilder::new(&self.program);
        cmd.args(&self.args);
        let home = || directories::BaseDirs::new().map(|dirs| dirs.home_dir().to_owned());
        if let Some(dir) = dir.or_else(home) {
            cmd.cwd(dir);
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("TERM_PROGRAM", "Rustmius");
        cmd.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
        // Apps opened from the Finder get no locale, and zsh then breaks accented letters.
        if cfg!(target_os = "macos")
            && ["LC_ALL", "LC_CTYPE", "LANG"]
                .iter()
                .all(|name| std::env::var_os(name).is_none())
        {
            cmd.env("LC_CTYPE", "UTF-8");
        }
        cmd
    }
}

/// Unlike `Path::exists`, also finds the aliases that Microsoft Store apps leave in the PATH.
fn is_present(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| !m.is_dir())
}

/// The shells found on this computer, the preferred one first.
#[cfg(windows)]
pub fn available_shells() -> Vec<LocalShell> {
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let in_path = |exe: &str| {
        std::env::split_paths(&std::env::var_os("PATH")?)
            .map(|dir| dir.join(exe))
            .find(|p| p.is_absolute() && is_present(p))
    };
    let mut shells = Vec::new();
    let mut add = |name: &str, program: Option<PathBuf>, args: &[&str]| {
        if let Some(program) = program.filter(|p| is_present(p)) {
            shells.push(LocalShell::new(name, program, args));
        }
    };
    let system = folder("SystemRoot").map(|root| root.join("System32"));
    let in_system = |exe: &str| system.as_ref().map(|dir| dir.join(exe));
    add("PowerShell", in_path("pwsh.exe"), &["-NoLogo"]);
    add(
        "Windows PowerShell",
        in_system("WindowsPowerShell\\v1.0\\powershell.exe"),
        &["-NoLogo"],
    );
    add("CMD", in_system("cmd.exe"), &[]);
    let git_bash = [
        folder("ProgramFiles").map(|dir| dir.join("Git\\bin\\bash.exe")),
        folder("LOCALAPPDATA").map(|dir| dir.join("Programs\\Git\\bin\\bash.exe")),
    ];
    add(
        "Git Bash",
        git_bash.into_iter().flatten().find(|p| is_present(p)),
        &["--login", "-i"],
    );
    if has_wsl_distribution() {
        add("WSL", in_system("wsl.exe"), &["~"]);
    }
    shells
}

/// Windows ships `wsl.exe` even when there is no Linux to start.
#[cfg(windows)]
fn has_wsl_distribution() -> bool {
    let key = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .open_subkey(key)
        .is_ok_and(|key| key.enum_keys().flatten().next().is_some())
}

/// The shells found on this computer, the user's own first.
#[cfg(unix)]
pub fn available_shells() -> Vec<LocalShell> {
    let own = PathBuf::from(CommandBuilder::new_default_prog().get_shell());
    let listed = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    shells_from(own, &listed)
}

#[cfg(any(unix, test))]
fn shells_from(own: PathBuf, listed: &str) -> Vec<LocalShell> {
    let listed = listed
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with('/'))
        .map(PathBuf::from);
    let mut shells: Vec<LocalShell> = Vec::new();
    for program in std::iter::once(own).chain(listed) {
        let Some(name) = program.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        // `/bin/zsh` and `/usr/bin/zsh` are usually the same one.
        if shells.iter().any(|s| s.name == name) || !is_present(&program) {
            continue;
        }
        // A login shell reads the profile, which apps opened from the desktop did not.
        shells.push(LocalShell::new(name, program.clone(), &["-l"]));
    }
    shells
}

/// The shell chosen in the settings, or the preferred one if it is unset or gone.
pub fn preferred_shell(chosen: &str) -> Option<LocalShell> {
    let mut shells = available_shells();
    let position = shells.iter().position(|s| s.id() == chosen).unwrap_or(0);
    (position < shells.len()).then(|| shells.swap_remove(position))
}

pub fn spawn_local_shell(
    rt: &tokio::runtime::Handle,
    shell: LocalShell,
    // The home folder if there is none.
    dir: Option<PathBuf>,
    cols: usize,
    rows: usize,
    ctx: Repaint,
) -> SshSession {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (evt_tx, evt_rx) = mpsc::channel(EVENT_CAPACITY);
    let task = rt.spawn(async move {
        let size = pty_size(cols as u32, rows as u32);
        if let Err(err) = run(shell, dir, size, cmd_rx, &evt_tx, &ctx).await {
            let _ = evt_tx.send(SshEvent::Error(format!("{err:#}"))).await;
        }
        let _ = evt_tx.send(SshEvent::Closed).await;
        ctx.request_repaint();
    });
    SshSession {
        cmd_tx,
        evt_rx,
        abort_handle: task.abort_handle(),
    }
}

fn pty_size(cols: u32, rows: u32) -> PtySize {
    let cells = |n: u32| n.clamp(1, u16::MAX.into()) as u16;
    PtySize {
        cols: cells(cols),
        rows: cells(rows),
        ..Default::default()
    }
}

struct RunningShell {
    master: Box<dyn MasterPty + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    /// Bytes for the shell. Writing can block, for example on a long paste nobody reads.
    input: std_mpsc::Sender<Vec<u8>>,
    exited: oneshot::Receiver<u32>,
    output_ended: oneshot::Receiver<()>,
}

fn start(
    shell: &LocalShell,
    dir: Option<PathBuf>,
    size: PtySize,
    evt_tx: mpsc::Sender<SshEvent>,
    ctx: Repaint,
) -> Result<RunningShell> {
    let pair = native_pty_system()
        .openpty(size)
        .context("Failed to open a local terminal")?;
    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    let mut child = pair
        .slave
        .spawn_command(shell.command(dir))
        .with_context(|| format!("Failed to start {}", shell.program.display()))?;
    drop(pair.slave);
    let killer = child.clone_killer();

    let (ended_tx, output_ended) = oneshot::channel();
    thread("local-shell-read", move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    // Keeps reading after the tab is gone: Windows cannot close the terminal
                    // until somebody has taken all of its output.
                    let _ = evt_tx.blocking_send(SshEvent::Output(buf[..n].to_vec()));
                    ctx.request_repaint();
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        let _ = ended_tx.send(());
    })?;

    let (input, input_rx) = std_mpsc::channel::<Vec<u8>>();
    thread("local-shell-write", move || {
        for bytes in input_rx {
            if writer
                .write_all(&bytes)
                .and_then(|()| writer.flush())
                .is_err()
            {
                break;
            }
        }
    })?;

    let (exit_tx, exited) = oneshot::channel();
    thread("local-shell-wait", move || {
        let code = child.wait().map_or(1, |status| status.exit_code());
        let _ = exit_tx.send(code);
    })?;

    Ok(RunningShell {
        master: pair.master,
        killer,
        input,
        exited,
        output_ended,
    })
}

fn thread(name: &str, body: impl FnOnce() + Send + 'static) -> Result<()> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(body)
        .context("Failed to start a thread")?;
    Ok(())
}

async fn run(
    shell: LocalShell,
    dir: Option<PathBuf>,
    size: PtySize,
    mut cmd_rx: mpsc::UnboundedReceiver<SshCommand>,
    evt_tx: &mpsc::Sender<SshEvent>,
    ctx: &Repaint,
) -> Result<()> {
    let (events, repaint) = (evt_tx.clone(), ctx.clone());
    let RunningShell {
        master,
        mut killer,
        input,
        mut exited,
        output_ended,
    } = tokio::task::spawn_blocking(move || start(&shell, dir, size, events, repaint)).await??;
    let _ = evt_tx.send(SshEvent::Connected).await;
    ctx.request_repaint();

    let code = loop {
        tokio::select! {
            code = &mut exited => break code.ok(),
            cmd = cmd_rx.recv() => match cmd {
                Some(SshCommand::Data(bytes)) => {
                    let _ = input.send(bytes);
                }
                Some(SshCommand::Resize { cols, rows }) => {
                    if let Err(e) = master.resize(pty_size(cols, rows)) {
                        tracing::warn!("Failed to resize the local terminal: {e:#}");
                    }
                }
                // Only sent to servers: local programs can already read local files.
                Some(SshCommand::Attach(_) | SshCommand::Preview(_)) => {}
                Some(SshCommand::Close) | None => break None,
            }
        }
    };
    drop(input);
    let ended = code.is_some();
    // Closing the terminal can wait for its programs, so it stays off the async threads.
    tokio::task::spawn_blocking(move || {
        if !ended {
            let _ = killer.kill();
        }
        drop(master);
    });
    let _ = tokio::time::timeout(LAST_OUTPUT_TIMEOUT, output_ended).await;
    if let Some(code) = code {
        let _ = evt_tx.send(SshEvent::ExitStatus(code)).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::terminal::{TermEvent, TerminalState};

    /// Feeds a terminal, answering its queries as the app does, until `done` or the end.
    async fn drive(
        session: &mut SshSession,
        term: &mut TerminalState,
        seen: &mut String,
        done: &str,
    ) -> Option<u32> {
        let mut code = None;
        let wait = Duration::from_secs(40);
        while let Some(event) = tokio::time::timeout(wait, session.evt_rx.recv())
            .await
            .unwrap_or_else(|_| panic!("no {done:?} in {seen:?}"))
        {
            match event {
                SshEvent::Output(bytes) => {
                    term.feed_bytes(&bytes);
                    seen.push_str(&String::from_utf8_lossy(&bytes));
                    for event in term.drain_events() {
                        if let TermEvent::PtyWrite(reply) = event {
                            let _ = session.cmd_tx.send(SshCommand::Data(reply.into_bytes()));
                        }
                    }
                    if !done.is_empty() && seen.contains(done) {
                        break;
                    }
                }
                SshEvent::ExitStatus(status) => code = Some(status),
                SshEvent::Error(e) => panic!("{e}"),
                SshEvent::Closed => break,
                _ => {}
            }
        }
        code
    }

    fn quick_shell() -> LocalShell {
        let name = if cfg!(windows) { "CMD" } else { "sh" };
        available_shells()
            .into_iter()
            .find(|s| s.name == name)
            .unwrap_or_else(|| LocalShell::new("sh", "/bin/sh".into(), &[]))
    }

    fn open(shell: LocalShell) -> (SshSession, TerminalState) {
        let rt = tokio::runtime::Handle::current();
        let session = spawn_local_shell(&rt, shell, None, 100, 30, Repaint::new(|| {}));
        (session, TerminalState::new(100, 30))
    }

    fn send(session: &SshSession, text: &str) {
        let data = SshCommand::Data(text.as_bytes().to_vec());
        session.cmd_tx.send(data).unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn runs_commands_and_reports_how_the_shell_ended() {
        let (mut session, mut term) = open(quick_shell());
        let mut seen = String::new();
        // The typed line is echoed too, so the text looked for only exists once it has run.
        let (line, result) = if cfg!(windows) {
            ("set /a 41000+77\r", "41077")
        } else {
            ("echo $((41000+77))\r", "41077")
        };
        send(&session, line);
        drive(&mut session, &mut term, &mut seen, result).await;
        send(&session, "exit 3\r");
        let code = drive(&mut session, &mut term, &mut seen, "").await;
        assert_eq!(code, Some(3), "{seen:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn closing_ends_the_shell_and_the_session() {
        let (mut session, mut term) = open(quick_shell());
        session
            .cmd_tx
            .send(SshCommand::Resize { cols: 60, rows: 20 })
            .unwrap();
        session.cmd_tx.send(SshCommand::Close).unwrap();
        let code = drive(&mut session, &mut term, &mut String::new(), "").await;
        assert_eq!(code, None);
        assert!(session.cmd_tx.is_closed());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_missing_shell_is_an_error() {
        let missing = LocalShell::new("x", std::env::temp_dir().join("no-such-shell"), &[]);
        let (mut session, _) = open(missing);
        let first = session.evt_rx.recv().await;
        assert!(matches!(first, Some(SshEvent::Error(_))), "{first:?}");
        let last = session.evt_rx.recv().await;
        assert!(matches!(last, Some(SshEvent::Closed)), "{last:?}");
    }

    #[test]
    fn an_unknown_choice_falls_back_to_the_preferred_shell() {
        let shells = available_shells();
        assert!(!shells.is_empty());
        assert_eq!(preferred_shell("").as_ref(), shells.first());
        assert_eq!(preferred_shell("no such shell").as_ref(), shells.first());
        let last = shells.last().unwrap();
        assert_eq!(preferred_shell(&last.id()).as_ref(), Some(last));
    }

    #[test]
    fn lists_each_shell_once() {
        let dir = std::env::temp_dir().join(format!("rustmius-shells-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let own = dir.join("zsh");
        std::fs::write(&own, "").unwrap();
        let shells = shells_from(own.clone(), "# list\n/nowhere/zsh\n/nowhere/fish\n");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(shells, [LocalShell::new("zsh", own, &["-l"])]);
    }
}
