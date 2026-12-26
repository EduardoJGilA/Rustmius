//! Agentless server monitoring & DevOps actions over SSH (CPU, RAM, disk, network, Docker, systemd, processes, ports).

use crate::core::ssh::{SshEvent, connect_authenticated};
use crate::repaint::Repaint;
use crate::storage::jump::ConnectTarget;
use crate::storage::known_hosts::KnownHostEntry;
use anyhow::{Context, Result, bail};
use russh::{ChannelMsg, Disconnect};
use std::time::Duration;
use tokio::sync::mpsc;

const EXEC_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, Default)]
pub struct DiskUsage {
    pub mount: String,
    pub used_bytes: u64,
    pub total_bytes: u64,
    pub percent: f32,
}

#[derive(Debug, Clone, Default)]
pub struct DockerContainer {
    pub id: String,
    pub name: String,
    pub image: String,
    pub status: String,
    pub running: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SystemdService {
    pub name: String,
    pub active_state: String,
    pub sub_state: String,
    pub description: String,
}

#[derive(Debug, Clone, Default)]
pub struct ProcessInfo {
    pub pid: String,
    pub user: String,
    pub cpu: String,
    pub mem: String,
    pub command: String,
}

#[derive(Debug, Clone, Default)]
pub struct OpenPort {
    pub proto: String,
    pub address: String,
    pub process: String,
}

#[derive(Debug, Clone, Default)]
pub struct ServerSnapshot {
    pub hostname: String,
    pub kernel: String,
    pub uptime: String,
    pub cpu_cores: u32,
    pub load_1: f32,
    pub load_5: f32,
    pub load_15: f32,
    pub mem_used_bytes: u64,
    pub mem_total_bytes: u64,
    pub net_rx_bytes: u64,
    pub net_tx_bytes: u64,
    pub disks: Vec<DiskUsage>,
    pub containers: Vec<DockerContainer>,
    pub services: Vec<SystemdService>,
    pub processes: Vec<ProcessInfo>,
    pub ports: Vec<OpenPort>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpsAction {
    Start,
    Stop,
    Restart,
}

impl OpsAction {
    fn as_str(self) -> &'static str {
        match self {
            OpsAction::Start => "start",
            OpsAction::Stop => "stop",
            OpsAction::Restart => "restart",
        }
    }
}

#[derive(Debug)]
pub enum MonitorCommand {
    Refresh,
    Docker { id: String, action: OpsAction },
    Service { unit: String, action: OpsAction },
    Close,
}

#[derive(Debug)]
pub enum MonitorEvent {
    Ssh(SshEvent),
    Snapshot(ServerSnapshot),
    ActionDone(String),
    Error(String),
    Closed,
}

pub struct MonitorHandle {
    pub cmd_tx: mpsc::UnboundedSender<MonitorCommand>,
    pub evt_rx: mpsc::Receiver<MonitorEvent>,
    abort_handle: tokio::task::AbortHandle,
}

impl MonitorHandle {
    pub fn abort(&self) {
        self.abort_handle.abort();
    }
}

pub fn spawn_monitor_session(
    rt: &tokio::runtime::Handle,
    target: Result<ConnectTarget>,
    vault_known_hosts: Vec<KnownHostEntry>,
    ctx: Repaint,
) -> MonitorHandle {
    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (evt_tx, evt_rx) = mpsc::channel(32);

    let join_handle = rt.spawn(async move {
        if let Err(err) = run_monitor(target, vault_known_hosts, cmd_rx, &evt_tx, &ctx).await {
            let _ = evt_tx.send(MonitorEvent::Error(format!("{err:#}"))).await;
            ctx.request_repaint();
        }
        let _ = evt_tx.send(MonitorEvent::Closed).await;
        ctx.request_repaint();
    });

    MonitorHandle {
        cmd_tx,
        evt_rx,
        abort_handle: join_handle.abort_handle(),
    }
}

fn is_safe_identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'@' | b':'))
}

const SNAPSHOT_SCRIPT: &str = concat!(
    "printf '===HOST===\\n'; hostname 2>/dev/null; uname -sr 2>/dev/null; ",
    "uptime -p 2>/dev/null || uptime 2>/dev/null; ",
    "printf '===CPU===\\n'; nproc 2>/dev/null || echo 1; cat /proc/loadavg 2>/dev/null || echo '0 0 0'; ",
    "printf '===MEM===\\n'; free -b 2>/dev/null | awk '/^Mem:/ {print $2, $3}'; ",
    "printf '===NET===\\n'; awk 'NR>2 && $1 !~ /^lo:/ {rx+=$2; tx+=$10} END {printf \"%.0f %.0f\\n\", rx, tx}' /proc/net/dev 2>/dev/null; ",
    "printf '===DISK===\\n'; df -PB1 -x tmpfs -x devtmpfs -x squashfs -x overlay 2>/dev/null | tail -n +2 | head -n 8; ",
    "printf '===DOCKER===\\n'; command -v docker >/dev/null 2>&1 && docker ps -a --format '{{.ID}}\\t{{.Names}}\\t{{.Image}}\\t{{.Status}}\\t{{.State}}' 2>/dev/null | head -n 25; ",
    "printf '===SYSTEMD===\\n'; command -v systemctl >/dev/null 2>&1 && systemctl list-units --type=service --no-pager --no-legend --plain 2>/dev/null | head -n 25; ",
    "printf '===PS===\\n'; ps -eo pid,user,%cpu,%mem,comm --sort=-%cpu 2>/dev/null | tail -n +2 | head -n 12; ",
    "printf '===PORTS===\\n'; (ss -tulpnH 2>/dev/null || netstat -tulpn 2>/dev/null | tail -n +3) | head -n 20"
);

async fn exec_capture(
    session: &russh::client::Handle<crate::core::ssh::ClientHandler>,
    cmd: &str,
) -> Result<String> {
    let mut channel = tokio::time::timeout(EXEC_TIMEOUT, session.channel_open_session())
        .await
        .context("Timed out opening exec channel")?
        .context("Failed to open exec channel")?;
    channel
        .exec(true, cmd)
        .await
        .context("Failed to execute remote command")?;

    let mut out = Vec::new();
    let mut err = Vec::new();
    let read_res = tokio::time::timeout(EXEC_TIMEOUT, async {
        while let Some(msg) = channel.wait().await {
            match msg {
                ChannelMsg::Data { data } => out.extend_from_slice(&data),
                ChannelMsg::ExtendedData { data, .. } => err.extend_from_slice(&data),
                ChannelMsg::Eof | ChannelMsg::Close => break,
                _ => {}
            }
        }
    })
    .await;
    let _ = channel.close().await;
    if read_res.is_err() {
        bail!("Remote command timed out");
    }
    if out.is_empty() && !err.is_empty() {
        return Ok(String::from_utf8_lossy(&err).into_owned());
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

async fn run_monitor(
    target: Result<ConnectTarget>,
    vault_known_hosts: Vec<KnownHostEntry>,
    mut cmd_rx: mpsc::UnboundedReceiver<MonitorCommand>,
    evt_tx: &mpsc::Sender<MonitorEvent>,
    ctx: &Repaint,
) -> Result<()> {
    let target = target?;
    let (ssh_tx, mut ssh_rx) = mpsc::channel::<SshEvent>(16);
    let forward_tx = evt_tx.clone();
    let forward_ctx = ctx.clone();
    let bridge = tokio::spawn(async move {
        while let Some(e) = ssh_rx.recv().await {
            let _ = forward_tx.send(MonitorEvent::Ssh(e)).await;
            forward_ctx.request_repaint();
        }
    });

    let conn = connect_authenticated(&target, vault_known_hosts, &ssh_tx, ctx).await;
    drop(ssh_tx);
    let _ = bridge.await;
    let conn = conn?;

    // Immediately collect the first snapshot on connect.
    match exec_capture(&conn.session, SNAPSHOT_SCRIPT).await {
        Ok(raw) => {
            let _ = evt_tx
                .send(MonitorEvent::Snapshot(parse_snapshot(&raw)))
                .await;
            ctx.request_repaint();
        }
        Err(e) => {
            let _ = evt_tx.send(MonitorEvent::Error(format!("{e:#}"))).await;
            ctx.request_repaint();
        }
    }

    while let Some(cmd) = cmd_rx.recv().await {
        match cmd {
            MonitorCommand::Refresh => match exec_capture(&conn.session, SNAPSHOT_SCRIPT).await {
                Ok(raw) => {
                    let _ = evt_tx
                        .send(MonitorEvent::Snapshot(parse_snapshot(&raw)))
                        .await;
                }
                Err(e) => {
                    let _ = evt_tx.send(MonitorEvent::Error(format!("{e:#}"))).await;
                }
            },
            MonitorCommand::Docker { id, action } => {
                if !is_safe_identifier(&id) {
                    let _ = evt_tx
                        .send(MonitorEvent::Error("Invalid container identifier".into()))
                        .await;
                } else {
                    let verb = action.as_str();
                    let cmd_str = format!("docker {verb} {id} 2>&1");
                    match exec_capture(&conn.session, &cmd_str).await {
                        Ok(_) => {
                            let _ = evt_tx
                                .send(MonitorEvent::ActionDone(format!("docker {verb} {id}")))
                                .await;
                            if let Ok(raw) = exec_capture(&conn.session, SNAPSHOT_SCRIPT).await {
                                let _ = evt_tx
                                    .send(MonitorEvent::Snapshot(parse_snapshot(&raw)))
                                    .await;
                            }
                        }
                        Err(e) => {
                            let _ = evt_tx.send(MonitorEvent::Error(format!("{e:#}"))).await;
                        }
                    }
                }
            }
            MonitorCommand::Service { unit, action } => {
                if !is_safe_identifier(&unit) {
                    let _ = evt_tx
                        .send(MonitorEvent::Error("Invalid service unit name".into()))
                        .await;
                } else {
                    let verb = action.as_str();
                    let cmd_str = format!(
                        "(systemctl {verb} {unit} 2>&1 || sudo -n systemctl {verb} {unit} 2>&1)"
                    );
                    match exec_capture(&conn.session, &cmd_str).await {
                        Ok(_) => {
                            let _ = evt_tx
                                .send(MonitorEvent::ActionDone(format!("systemctl {verb} {unit}")))
                                .await;
                            if let Ok(raw) = exec_capture(&conn.session, SNAPSHOT_SCRIPT).await {
                                let _ = evt_tx
                                    .send(MonitorEvent::Snapshot(parse_snapshot(&raw)))
                                    .await;
                            }
                        }
                        Err(e) => {
                            let _ = evt_tx.send(MonitorEvent::Error(format!("{e:#}"))).await;
                        }
                    }
                }
            }
            MonitorCommand::Close => break,
        }
        ctx.request_repaint();
    }

    let _ = conn
        .session
        .disconnect(Disconnect::ByApplication, "", "en")
        .await;
    Ok(())
}

pub fn parse_snapshot(raw: &str) -> ServerSnapshot {
    let mut snap = ServerSnapshot {
        cpu_cores: 1,
        ..Default::default()
    };
    let mut section = "";
    let mut host_lines: Vec<&str> = Vec::new();
    let mut cpu_lines: Vec<&str> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("===") && trimmed.ends_with("===") {
            section = trimmed;
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        match section {
            "===HOST===" => host_lines.push(trimmed),
            "===CPU===" => cpu_lines.push(trimmed),
            "===MEM===" => {
                let mut parts = trimmed.split_whitespace();
                if let (Some(tot), Some(used)) = (parts.next(), parts.next()) {
                    snap.mem_total_bytes = tot.parse().unwrap_or(0);
                    snap.mem_used_bytes = used.parse().unwrap_or(0);
                }
            }
            "===NET===" => {
                let mut parts = trimmed.split_whitespace();
                if let (Some(rx), Some(tx)) = (parts.next(), parts.next()) {
                    snap.net_rx_bytes = rx.parse().unwrap_or(0);
                    snap.net_tx_bytes = tx.parse().unwrap_or(0);
                }
            }
            "===DISK===" => {
                let cols: Vec<&str> = trimmed.split_whitespace().collect();
                if cols.len() >= 6 {
                    let total: u64 = cols[1].parse().unwrap_or(0);
                    let used: u64 = cols[2].parse().unwrap_or(0);
                    let pct: f32 = cols[4].trim_end_matches('%').parse().unwrap_or(0.0);
                    let mount = cols[5..].join(" ");
                    if total > 0 {
                        snap.disks.push(DiskUsage {
                            mount,
                            used_bytes: used,
                            total_bytes: total,
                            percent: pct.clamp(0.0, 100.0),
                        });
                    }
                }
            }
            "===DOCKER===" => {
                let cols: Vec<&str> = trimmed.split('\t').collect();
                if cols.len() >= 5 {
                    snap.containers.push(DockerContainer {
                        id: cols[0].to_string(),
                        name: cols[1].to_string(),
                        image: cols[2].to_string(),
                        status: cols[3].to_string(),
                        running: cols[4].eq_ignore_ascii_case("running"),
                    });
                }
            }
            "===SYSTEMD===" => {
                let cols: Vec<&str> = trimmed.split_whitespace().collect();
                if cols.len() >= 4 {
                    snap.services.push(SystemdService {
                        name: cols[0].to_string(),
                        active_state: cols[2].to_string(),
                        sub_state: cols[3].to_string(),
                        description: cols.get(4..).map(|s| s.join(" ")).unwrap_or_default(),
                    });
                }
            }
            "===PS===" => {
                let cols: Vec<&str> = trimmed.split_whitespace().collect();
                if cols.len() >= 5 {
                    snap.processes.push(ProcessInfo {
                        pid: cols[0].to_string(),
                        user: cols[1].to_string(),
                        cpu: cols[2].to_string(),
                        mem: cols[3].to_string(),
                        command: cols[4..].join(" "),
                    });
                }
            }
            "===PORTS===" => {
                let cols: Vec<&str> = trimmed.split_whitespace().collect();
                if cols.len() >= 5 {
                    let proto = cols[0].to_string();
                    let address = cols[4].to_string();
                    let process = cols.get(6).copied().unwrap_or("").to_string();
                    snap.ports.push(OpenPort {
                        proto,
                        address,
                        process,
                    });
                }
            }
            _ => {}
        }
    }

    if let Some(&h) = host_lines.first() {
        snap.hostname = h.to_string();
    }
    if let Some(&k) = host_lines.get(1) {
        snap.kernel = k.to_string();
    }
    if let Some(&u) = host_lines.get(2) {
        snap.uptime = u.to_string();
    }
    if let Some(&c) = cpu_lines.first() {
        snap.cpu_cores = c.parse::<u32>().unwrap_or(1).max(1);
    }
    if let Some(&loads) = cpu_lines.get(1) {
        let mut p = loads.split_whitespace();
        snap.load_1 = p.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        snap.load_5 = p.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        snap.load_15 = p.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    }

    snap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_server_snapshot() {
        let raw = "\
===HOST===
prod-01
Linux 6.8.0
up 12 days, 4 hours
===CPU===
4
1.20 0.85 0.50 1/240 1234
===MEM===
8589934592 3221225472
===NET===
1048576 2097152
===DISK===
/dev/sda1 100000000000 42000000000 58000000000 42% /
===DOCKER===
abc123\tnginx\tnginx:alpine\tUp 3 days\trunning
def456\tredis\tredis:7\tExited (0)\texited
===SYSTEMD===
sshd.service loaded active running OpenSSH Daemon
===PS===
101 root 12.5 3.1 nginx
===PORTS===
tcp LISTEN 0 511 0.0.0.0:443 0.0.0.0:* users:((\"nginx\",pid=101))
";
        let snap = parse_snapshot(raw);
        assert_eq!(snap.hostname, "prod-01");
        assert_eq!(snap.cpu_cores, 4);
        assert!((snap.load_1 - 1.2).abs() < 0.01);
        assert_eq!(snap.mem_total_bytes, 8589934592);
        assert_eq!(snap.mem_used_bytes, 3221225472);
        assert_eq!(snap.disks.len(), 1);
        assert_eq!(snap.disks[0].mount, "/");
        assert_eq!(snap.containers.len(), 2);
        assert!(snap.containers[0].running);
        assert!(!snap.containers[1].running);
        assert_eq!(snap.services.len(), 1);
        assert_eq!(snap.services[0].name, "sshd.service");
        assert_eq!(snap.processes.len(), 1);
        assert_eq!(snap.ports.len(), 1);
        assert_eq!(snap.ports[0].address, "0.0.0.0:443");
    }

    #[test]
    fn rejects_unsafe_identifiers() {
        assert!(is_safe_identifier("nginx-web_1.service"));
        assert!(is_safe_identifier("user@1000.service"));
        assert!(!is_safe_identifier("nginx; rm -rf /"));
        assert!(!is_safe_identifier("$(whoami)"));
        assert!(!is_safe_identifier(""));
    }
}
