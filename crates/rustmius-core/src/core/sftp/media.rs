//! Sending files to a terminal session, and looking at remote media without downloading it.

use crate::core::ssh::ClientHandler;
use anyhow::{Context, Result, bail};
use russh::client::Handle;
use russh_sftp::client::SftpSession;
use std::io::SeekFrom;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncSeekExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

const STEP_TIMEOUT: Duration = Duration::from_secs(15);
const CHUNK: usize = 256 * 1024;
/// Larger images are left to "Open with...".
pub const MAX_PREVIEW_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum AttachmentData {
    Bytes(Vec<u8>),
    File(PathBuf),
}

/// A file pasted or dropped onto a terminal.
#[derive(Debug, Clone)]
pub struct Attachment {
    pub name: String,
    pub data: AttachmentData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    /// Video or audio that browsers play, with its MIME type.
    Stream(&'static str),
}

pub fn media_kind(name: &str) -> Option<MediaKind> {
    let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => MediaKind::Image,
        "mp4" | "m4v" => MediaKind::Stream("video/mp4"),
        "mov" => MediaKind::Stream("video/quicktime"),
        "webm" => MediaKind::Stream("video/webm"),
        "mp3" => MediaKind::Stream("audio/mpeg"),
        "m4a" => MediaKind::Stream("audio/mp4"),
        "wav" => MediaKind::Stream("audio/wav"),
        "ogg" => MediaKind::Stream("audio/ogg"),
        "flac" => MediaKind::Stream("audio/flac"),
        _ => return None,
    })
}

/// Keeps a file name readable while leaving nothing a shell would interpret.
fn safe_name(name: &str) -> String {
    let safe: Vec<char> = name
        .chars()
        .map(|c| match c {
            '.' | '_' | '-' => c,
            c if c.is_alphanumeric() => c,
            _ => '_',
        })
        .collect();
    // The end is kept, because programs look at the extension.
    safe[safe.len().saturating_sub(80)..].iter().collect()
}

fn shell_escape(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for c in path.chars() {
        if !c.is_alphanumeric() && !"/._-:".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

async fn open_sftp(session: &Handle<ClientHandler>) -> Result<SftpSession> {
    let open = async {
        let channel = session.channel_open_session().await?;
        channel.request_subsystem(true, "sftp").await?;
        anyhow::Ok(SftpSession::new(channel.into_stream()).await?)
    };
    tokio::time::timeout(STEP_TIMEOUT, open)
        .await
        .context("Timed out opening SFTP")?
        .context("The server does not offer SFTP")
}

/// Uploads files to `~/.cache/rustmius`, readable only by the user, and returns their paths ready
/// to be typed into a shell.
pub(crate) async fn upload_attachments(
    session: &Handle<ClientHandler>,
    files: Vec<Attachment>,
) -> Result<String> {
    for file in &files {
        if let AttachmentData::File(path) = &file.data
            && !std::fs::metadata(path)?.is_file()
        {
            bail!("\"{}\" is a folder; use SFTP to send it", file.name);
        }
    }
    let sftp = open_sftp(session).await?;
    let home = sftp.canonicalize(".").await?;
    let mut dir = home.trim_end_matches('/').to_string();
    for part in [".cache", "rustmius"] {
        dir = format!("{dir}/{part}");
        // Fails if it already exists. If it is missing for another reason, creating files fails.
        let _ = sftp.create_dir(&dir).await;
    }
    let mut private = russh_sftp::protocol::FileAttributes::empty();
    private.permissions = Some(0o700);
    sftp.set_metadata(&dir, private)
        .await
        .context("Could not prepare ~/.cache/rustmius")?;

    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f");
    let mut typed = String::new();
    for (i, file) in files.into_iter().enumerate() {
        let path = format!("{dir}/{stamp}-{i}-{}", safe_name(&file.name));
        let mut remote = sftp.create(&path).await?;
        match file.data {
            AttachmentData::Bytes(bytes) => remote.write_all(&bytes).await?,
            AttachmentData::File(local) => {
                let mut local = std::fs::File::open(local)?;
                let mut buf = vec![0u8; CHUNK];
                loop {
                    let n = std::io::Read::read(&mut local, &mut buf)?;
                    if n == 0 {
                        break;
                    }
                    remote.write_all(&buf[..n]).await?;
                }
            }
        }
        remote.close().await?;
        typed.push_str(&shell_escape(&path));
        typed.push(' ');
    }
    let _ = sftp.close().await;
    Ok(typed)
}

/// Reads an image at a path seen in the terminal, which may start with `~`.
pub(crate) async fn download_preview(
    session: &Handle<ClientHandler>,
    path: &str,
) -> Result<Vec<u8>> {
    let sftp = open_sftp(session).await?;
    let home = sftp.canonicalize(".").await?;
    let path = match path.strip_prefix("~/") {
        Some(rest) => format!("{}/{rest}", home.trim_end_matches('/')),
        None => path.to_string(),
    };
    let content = read_preview(&sftp, &path).await;
    let _ = sftp.close().await;
    content
}

pub(crate) async fn read_preview(sftp: &SftpSession, path: &str) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let file = sftp.open(path).await?;
    file.take(MAX_PREVIEW_BYTES + 1)
        .read_to_end(&mut bytes)
        .await?;
    if bytes.len() as u64 > MAX_PREVIEW_BYTES {
        bail!("Too large to preview");
    }
    Ok(bytes)
}

/// Serves one remote file to this computer's browser, reading only the parts it asks for.
/// Returns its secret URL and the server, which runs until dropped.
pub(crate) async fn serve(
    sftp: Arc<SftpSession>,
    path: String,
    mime: &'static str,
) -> Result<(String, impl Future<Output = ()> + Send + 'static)> {
    let size = sftp.metadata(&path).await?.size;
    let size = size.context("The server did not report the file size")?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    // Other programs on this computer can reach the port, but not guess the address.
    let route = format!("/{}", uuid::Uuid::new_v4().simple());
    let url = format!("http://{}{route}", listener.local_addr()?);
    let server = async move {
        let mut requests = JoinSet::new();
        loop {
            tokio::select! {
                Ok((tcp, _)) = listener.accept() => {
                    let (sftp, path, route) = (sftp.clone(), path.clone(), route.clone());
                    requests.spawn(async move {
                        // Browsers drop the connection whenever the user seeks.
                        let _ = answer(tcp, &sftp, &path, &route, size, mime).await;
                    });
                }
                Some(_) = requests.join_next() => {}
            }
        }
    };
    Ok((url, server))
}

/// The bytes to send for a `Range` header: `Ok(None)` is the whole file, `Err` is unsatisfiable.
fn parse_range(header: Option<&str>, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(spec) = header.and_then(|h| h.trim().strip_prefix("bytes=")) else {
        return Ok(None);
    };
    let Some((from, to)) = spec.split_once('-') else {
        return Ok(None);
    };
    let range = match (from.trim().parse::<u64>(), to.trim().parse::<u64>()) {
        (Ok(from), Ok(to)) => (from, to.min(size.saturating_sub(1))),
        (Ok(from), Err(_)) if to.trim().is_empty() => (from, size.saturating_sub(1)),
        (Err(_), Ok(last)) if from.trim().is_empty() && last > 0 => {
            (size.saturating_sub(last), size.saturating_sub(1))
        }
        // Several ranges at once, or nonsense: sending everything is always allowed.
        _ => return Ok(None),
    };
    if size == 0 || range.0 > range.1 {
        return Err(());
    }
    Ok(Some(range))
}

async fn answer(
    tcp: TcpStream,
    sftp: &SftpSession,
    path: &str,
    route: &str,
    size: u64,
    mime: &str,
) -> Result<()> {
    let (read, mut write) = tcp.into_split();
    let mut lines = BufReader::new(read.take(16 * 1024)).lines();
    let (request, range) = tokio::time::timeout(STEP_TIMEOUT, async {
        let request = lines.next_line().await?.unwrap_or_default();
        let mut range = None;
        while let Some(line) = lines.next_line().await? {
            if line.is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("range")
            {
                range = Some(value.to_string());
            }
        }
        anyhow::Ok((request, range))
    })
    .await??;

    let mut words = request.split(' ');
    let (method, target) = (words.next(), words.next());
    if target != Some(route) || !matches!(method, Some("GET" | "HEAD")) {
        write
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    }
    let (status, start, length) = match parse_range(range.as_deref(), size) {
        Ok(None) => ("200 OK".to_string(), 0, size),
        Ok(Some((from, to))) => (
            format!("206 Partial Content\r\nContent-Range: bytes {from}-{to}/{size}"),
            from,
            to - from + 1,
        ),
        Err(()) => (
            format!("416 Range Not Satisfiable\r\nContent-Range: bytes */{size}"),
            0,
            0,
        ),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {length}\r\n\
         Accept-Ranges: bytes\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
    );
    write.write_all(head.as_bytes()).await?;
    if method == Some("HEAD") || length == 0 {
        return Ok(());
    }
    let mut file = sftp.open(path).await?;
    file.seek(SeekFrom::Start(start)).await?;
    let mut left = length;
    let mut buf = vec![0u8; CHUNK];
    while left > 0 {
        let want = left.min(CHUNK as u64) as usize;
        let n = file.read(&mut buf[..want]).await?;
        if n == 0 {
            break;
        }
        write.write_all(&buf[..n]).await?;
        left -= n as u64;
    }
    write.shutdown().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_paths_are_safe_to_type() {
        assert_eq!(safe_name("a b;$(rm).png"), "a_b___rm_.png");
        assert_eq!(safe_name("captura ñ.PNG"), "captura_ñ.PNG");
        assert!(safe_name(&"x".repeat(300)).len() == 80);
        assert_eq!(shell_escape("/home/a b/c.png"), "/home/a\\ b/c.png");
    }

    #[test]
    fn ranges_follow_what_players_ask_for() {
        assert_eq!(parse_range(None, 100), Ok(None));
        assert_eq!(parse_range(Some("bytes=0-1"), 100), Ok(Some((0, 1))));
        assert_eq!(parse_range(Some("bytes=40-"), 100), Ok(Some((40, 99))));
        assert_eq!(parse_range(Some("bytes=-10"), 100), Ok(Some((90, 99))));
        assert_eq!(parse_range(Some("bytes=50-999"), 100), Ok(Some((50, 99))));
        assert_eq!(parse_range(Some("bytes=0-1,5-6"), 100), Ok(None));
        assert_eq!(parse_range(Some("bytes=100-"), 100), Err(()));
        assert_eq!(parse_range(Some("bytes=0-"), 0), Err(()));
    }

    /// Needs a disposable server on this computer, as `port:user:private key path` in
    /// `RUSTMIUS_TEST_SFTP`.
    #[tokio::test]
    #[ignore = "needs a disposable SSH server"]
    async fn uploads_previews_and_streams_against_a_real_server() {
        use crate::core::ssh::{HostKeyDecision, connect_authenticated, test_server};
        use crate::storage::jump::{ConnectTarget, Hop};
        use crate::storage::{AuthMethod, Host};

        let config = std::env::var("RUSTMIUS_TEST_SFTP").unwrap();
        let parts: Vec<&str> = config.splitn(3, ':').collect();
        let mut host = Host::new("test", "127.0.0.1", parts[1]);
        host.port = parts[0].parse().unwrap();
        host.auth = AuthMethod::PrivateKey {
            path: parts[2].into(),
        };
        let target = ConnectTarget {
            jumps: Vec::new(),
            hop: Hop {
                host,
                keys: Vec::new(),
            },
        };
        let (evt_tx, evt_rx) = tokio::sync::mpsc::channel(16);
        test_server::answer_host_keys(evt_rx, HostKeyDecision::AllowOnce);
        let ctx = crate::repaint::Repaint::default();
        let session = connect_authenticated(&target, Vec::new(), &evt_tx, &ctx)
            .await
            .unwrap();

        let content: Vec<u8> = (0..900_000u32).map(|i| (i % 251) as u8).collect();
        let local = std::env::temp_dir().join(format!("rustmius-{}.bin", uuid::Uuid::new_v4()));
        std::fs::write(&local, &content).unwrap();
        let folder = Attachment {
            name: "tmp".into(),
            data: AttachmentData::File(std::env::temp_dir()),
        };
        assert!(upload_attachments(&session, vec![folder]).await.is_err());
        let files = vec![
            Attachment {
                name: "a b.png".into(),
                data: AttachmentData::Bytes(b"small".to_vec()),
            },
            Attachment {
                name: "video.mp4".into(),
                data: AttachmentData::File(local.clone()),
            },
        ];
        let typed = upload_attachments(&session, files).await.unwrap();
        std::fs::remove_file(local).unwrap();
        let paths: Vec<String> = typed.split_whitespace().map(String::from).collect();
        assert!(paths[0].ends_with("-0-a_b.png") && paths[1].ends_with("-1-video.mp4"));

        let sftp = Arc::new(open_sftp(&session).await.unwrap());
        assert_eq!(read_preview(&sftp, &paths[0]).await.unwrap(), b"small");
        assert!(read_preview(&sftp, &paths[1]).await.unwrap() == content);

        let name = paths[0].rsplit_once('/').unwrap().1;
        let from_home = format!("~/.cache/rustmius/{name}");
        for path in [&paths[0], &from_home] {
            assert_eq!(download_preview(&session, path).await.unwrap(), b"small");
        }
        assert!(download_preview(&session, "~/missing.png").await.is_err());

        let (url, server) = serve(sftp.clone(), paths[1].clone(), "video/mp4")
            .await
            .unwrap();
        let server = tokio::spawn(server);
        let (addr, route) = url[7..].split_once('/').unwrap();
        let get = async |route: &str, range: &str| {
            let mut tcp = TcpStream::connect(addr).await.unwrap();
            let request = format!("GET /{route} HTTP/1.1\r\nHost: x\r\n{range}\r\n");
            tcp.write_all(request.as_bytes()).await.unwrap();
            let mut answer = Vec::new();
            tcp.read_to_end(&mut answer).await.unwrap();
            let split = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
            let head = String::from_utf8(answer[..split].to_vec()).unwrap();
            (head, answer[split + 4..].to_vec())
        };
        let (head, body) = get(route, "").await;
        assert!(head.starts_with("HTTP/1.1 200") && body == content);
        let (head, body) = get(route, "Range: bytes=600000-600999\r\n").await;
        assert!(head.contains("206") && head.contains("bytes 600000-600999/900000"));
        assert!(body == content[600_000..601_000]);
        assert!(get("guess", "").await.0.contains("404"));
        server.abort();

        let (dir, name) = paths[1].rsplit_once('/').unwrap();
        let home = sftp.canonicalize(".").await.unwrap();
        use crate::core::sftp::remote::resolve;
        assert_eq!(
            resolve(&sftp, "~/.cache/rustmius/../rustmius", &home)
                .await
                .unwrap(),
            (dir.to_string(), None)
        );
        assert_eq!(
            resolve(&sftp, &paths[1], &home).await.unwrap(),
            (dir.to_string(), Some(name.to_string()))
        );
        assert!(resolve(&sftp, "/does/not/exist", &home).await.is_err());
        let results = Arc::new(std::sync::Mutex::new(Default::default()));
        let request = crate::core::sftp::SearchRequest {
            root: dir.to_string(),
            query: name.to_uppercase(),
            hidden: false,
            results: Arc::downgrade(&results),
        };
        crate::core::sftp::search::search_remote(sftp.clone(), request, ctx.clone()).await;
        {
            let results: &crate::core::sftp::SearchResults = &results.lock().unwrap();
            assert!(results.done && results.hits.len() == 1);
            assert_eq!(results.hits[0].path, paths[1]);
        }

        for path in &paths {
            sftp.remove_file(path).await.unwrap();
        }
    }
}
