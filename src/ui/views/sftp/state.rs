//! State types and path/permission helpers for the two-panel SFTP UI.

use super::preview::ImagePreview;
use crate::core::sftp::{FileEntry, SearchResults, SortColumn, default_local_dir, sort_entries};
use crate::storage::{Host, HostSource, OsKind};
use egui::{Color32, Pos2, Rect};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub(super) const FOLDER_BLUE: Color32 = Color32::from_rgb(0x4A, 0xA8, 0xEA);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneSide {
    Left,
    Right,
}

impl PaneSide {
    pub fn opposite(self) -> Self {
        match self {
            PaneSide::Left => PaneSide::Right,
            PaneSide::Right => PaneSide::Left,
        }
    }
}

/// A search by name below a folder. Dropping it stops the search.
#[derive(Debug, Clone)]
pub struct PanelSearch {
    pub root: String,
    pub query: String,
    pub results: Arc<Mutex<SearchResults>>,
}

#[derive(Debug, Clone)]
pub struct PanelState {
    pub path: String,
    pub home_dir: Option<String>,
    pub editing_path: bool,
    pub path_draft: String,
    pub path_focus_requested: bool,
    pub path_copied_until: Option<f64>,
    pub history_back: Vec<String>,
    pub history_fwd: Vec<String>,
    pub entries: Vec<FileEntry>,
    pub sort: (SortColumn, bool),
    pub selected: Option<String>,
    pub selected_items: HashSet<String>,
    pub show_hidden: bool,
    pub filter_open: bool,
    pub filter_query: String,
    pub search: Option<PanelSearch>,
    /// Scroll to the selected entry once it is listed.
    pub reveal: bool,
    pub loading: bool,
    pub error: Option<String>,
}

impl PanelState {
    pub fn new(initial_path: String) -> Self {
        Self {
            path: initial_path,
            home_dir: None,
            editing_path: false,
            path_draft: String::new(),
            path_focus_requested: false,
            path_copied_until: None,
            history_back: Vec::new(),
            history_fwd: Vec::new(),
            entries: Vec::new(),
            sort: (SortColumn::Name, true),
            selected: None,
            selected_items: HashSet::new(),
            show_hidden: false,
            filter_open: false,
            filter_query: String::new(),
            search: None,
            reveal: false,
            loading: false,
            error: None,
        }
    }

    pub fn new_local() -> Self {
        let dir = default_local_dir().to_string_lossy().into_owned();
        let mut s = Self::new(dir.clone());
        s.home_dir = Some(dir);
        s
    }

    pub fn begin_path_edit(&mut self) {
        self.editing_path = true;
        self.path_draft = self.path.clone();
        self.path_focus_requested = true;
    }

    pub fn cancel_path_edit(&mut self) {
        self.editing_path = false;
        self.path_focus_requested = false;
    }

    pub fn navigate(&mut self, new_path: String) {
        self.editing_path = false;
        self.path_focus_requested = false;
        if new_path == self.path {
            return;
        }
        let prev = std::mem::replace(&mut self.path, new_path);
        self.history_back.push(prev);
        self.history_fwd.clear();
        self.selected = None;
        self.selected_items.clear();
        self.error = None;
    }

    /// Shows a folder the user went straight to, pointing at one of its files.
    pub fn arrive(&mut self, dir: String, select: Option<String>) {
        self.navigate(dir);
        self.error = None;
        self.search = None;
        self.filter_open = false;
        self.filter_query.clear();
        if let Some(name) = select {
            self.show_hidden |= name.starts_with('.');
            self.selected_items = HashSet::from([name.clone()]);
            self.selected = Some(name);
            self.reveal = true;
        }
    }

    pub fn back(&mut self) -> Option<String> {
        let prev = self.history_back.pop()?;
        let cur = std::mem::replace(&mut self.path, prev.clone());
        self.history_fwd.push(cur);
        self.selected = None;
        self.selected_items.clear();
        self.error = None;
        Some(prev)
    }

    pub fn forward(&mut self) -> Option<String> {
        let next = self.history_fwd.pop()?;
        let cur = std::mem::replace(&mut self.path, next.clone());
        self.history_back.push(cur);
        self.selected = None;
        self.selected_items.clear();
        self.error = None;
        Some(next)
    }

    pub fn up(&mut self) -> Option<String> {
        let parent = parent_path(&self.path)?;
        self.navigate(parent.clone());
        Some(parent)
    }

    pub fn set_entries(&mut self, mut entries: Vec<FileEntry>) {
        sort_entries(&mut entries, self.sort.0, self.sort.1);
        self.selected_items
            .retain(|name| entries.iter().any(|e| &e.name == name));
        if let Some(sel) = &self.selected
            && sel != ".."
            && !entries.iter().any(|e| &e.name == sel)
        {
            self.selected = self.selected_items.iter().next().cloned();
        }
        self.entries = entries;
        self.loading = false;
        self.error = None;
    }

    pub fn toggle_sort(&mut self, col: SortColumn) {
        if self.sort.0 == col {
            self.sort.1 = !self.sort.1;
        } else {
            self.sort = (col, true);
        }
        sort_entries(&mut self.entries, self.sort.0, self.sort.1);
    }

    pub fn visible_entries(&self) -> Vec<&FileEntry> {
        let q = self.filter_query.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .filter(|e| self.show_hidden || !e.name.starts_with('.'))
            .filter(|e| q.is_empty() || e.name.to_ascii_lowercase().contains(&q))
            .collect()
    }

    pub fn single_selected_entry(&self) -> Option<FileEntry> {
        if self.selected_items.len() > 1 {
            return None;
        }
        if self.selected_items.len() == 1
            && let Some(name) = self.selected_items.iter().next()
        {
            return self.entries.iter().find(|e| &e.name == name).cloned();
        }
        if let Some(name) = &self.selected
            && name != ".."
        {
            return self.entries.iter().find(|e| &e.name == name).cloned();
        }
        None
    }

    pub fn selected_entries(&self) -> Vec<FileEntry> {
        let mut out: Vec<FileEntry> = self
            .entries
            .iter()
            .filter(|e| self.selected_items.contains(&e.name))
            .cloned()
            .collect();
        if out.is_empty()
            && let Some(single) = self.single_selected_entry()
        {
            out.push(single);
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneStatus {
    NoHost,
    Local,
    Connecting,
    Connected,
    Error(String),
}

impl PaneStatus {
    pub fn is_browsable(&self) -> bool {
        matches!(self, PaneStatus::Local | PaneStatus::Connected)
    }
}

pub struct PaneViewInfo<'a> {
    pub status: &'a PaneStatus,
    pub title: &'a str,
    pub hostname: &'a str,
    pub port: u16,
    pub os: OsKind,
    pub source: &'a HostSource,
    pub show_logs: bool,
    pub logs: &'a [String],
    pub bookmarks: &'a [String],
}

#[derive(Debug, Clone)]
pub struct SftpBookmarksMenu {
    pub side: PaneSide,
    pub anchor: Rect,
    pub just_opened: bool,
}

#[derive(Debug, Clone)]
pub struct TextEditorState {
    pub side: PaneSide,
    pub path: String,
    pub name: String,
    pub content: String,
    pub original: String,
    pub loading: bool,
    pub saving: bool,
    pub error: Option<String>,
    pub saved_notice_until: Option<f64>,
}

impl TextEditorState {
    pub fn new(side: PaneSide, path: String, name: String) -> Self {
        Self {
            side,
            path,
            name,
            content: String::new(),
            original: String::new(),
            loading: true,
            saving: false,
            error: None,
            saved_notice_until: None,
        }
    }

    pub fn is_dirty(&self) -> bool {
        !self.loading && self.content != self.original
    }
}

#[derive(Debug, Clone)]
pub struct SftpContextMenu {
    pub side: PaneSide,
    pub pos: Pos2,
    pub target: Option<FileEntry>,
    pub just_opened: bool,
}

#[derive(Debug, Clone)]
pub struct SftpActionsMenu {
    pub side: PaneSide,
    pub anchor: Rect,
    pub just_opened: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteItem {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone)]
pub enum SftpDialog {
    NewFolder {
        side: PaneSide,
        parent_path: String,
        name: String,
    },
    Rename {
        side: PaneSide,
        old_path: String,
        new_name: String,
    },
    DeleteConfirm {
        side: PaneSide,
        items: Vec<DeleteItem>,
    },
    EditPermissions {
        side: PaneSide,
        path: String,
        parent_path: String,
        mode_bits: u32,
        owner: String,
        group: String,
    },
    FileExists {
        from: PaneSide,
        entry: FileEntry,
    },
    ReuploadConfirm {
        file_name: String,
        local_path: PathBuf,
    },
}

#[derive(Debug, Clone)]
pub struct SftpDragState {
    pub from: PaneSide,
    pub entries: Vec<FileEntry>,
}

#[derive(Debug, Clone)]
pub struct SftpTransfer {
    pub id: u64,
    pub file_name: String,
    pub transferred: u64,
    pub total: u64,
    pub is_upload: bool,
}

pub const MAX_QUICK_EDIT_BYTES: u64 = 512 * 1024;

pub(super) fn can_preview(entry: &FileEntry) -> bool {
    !entry.is_dir && crate::core::sftp::media_kind(&entry.name).is_some()
}

pub fn can_edit_text(entry: &FileEntry) -> bool {
    if entry.is_dir {
        return false;
    }
    if let Some(sz) = entry.size
        && sz > MAX_QUICK_EDIT_BYTES
    {
        return false;
    }
    let lower = entry.name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "dockerfile"
            | "makefile"
            | "readme"
            | "license"
            | ".gitignore"
            | ".dockerignore"
            | ".env"
            | ".bashrc"
            | ".zshrc"
            | ".profile"
            | "fstab"
            | "hosts"
            | "crontab"
    ) || lower.starts_with(".env.")
    {
        return true;
    }
    let Some((_, ext)) = lower.rsplit_once('.') else {
        return false;
    };
    matches!(
        ext,
        "txt"
            | "md"
            | "markdown"
            | "json"
            | "jsonc"
            | "yml"
            | "yaml"
            | "toml"
            | "ini"
            | "conf"
            | "cfg"
            | "env"
            | "sh"
            | "bash"
            | "zsh"
            | "fish"
            | "ps1"
            | "bat"
            | "cmd"
            | "py"
            | "rs"
            | "js"
            | "mjs"
            | "cjs"
            | "ts"
            | "tsx"
            | "jsx"
            | "html"
            | "htm"
            | "css"
            | "scss"
            | "sql"
            | "xml"
            | "svg"
            | "log"
            | "csv"
            | "service"
            | "timer"
            | "socket"
            | "nginx"
            | "c"
            | "h"
            | "cpp"
            | "hpp"
            | "go"
            | "java"
            | "kt"
            | "rb"
            | "php"
            | "lua"
            | "vim"
    )
}

pub struct SftpUiState {
    pub preview: Option<ImagePreview>,
    pub text_editor: Option<TextEditorState>,
    pub context_menu: Option<SftpContextMenu>,
    pub actions_menu: Option<SftpActionsMenu>,
    pub bookmarks_menu: Option<SftpBookmarksMenu>,
    pub dialog: Option<SftpDialog>,
    pub dragging: Option<SftpDragState>,
    pub transfers: Vec<SftpTransfer>,
    pub transfers_expanded: bool,
    pub split_ratio: f32,
    pub active_side: PaneSide,
}

impl Default for SftpUiState {
    fn default() -> Self {
        Self {
            preview: None,
            text_editor: None,
            context_menu: None,
            actions_menu: None,
            bookmarks_menu: None,
            dialog: None,
            dragging: None,
            transfers: Vec::new(),
            transfers_expanded: false,
            split_ratio: 0.5,
            active_side: PaneSide::Right,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReuploadChoice {
    Cancel,
    UploadOnce,
    AlwaysUpload,
}

pub enum SftpViewAction {
    None,
    Navigate {
        side: PaneSide,
        path: String,
    },
    /// Opens a typed path, or the folder of a file.
    GoTo {
        side: PaneSide,
        path: String,
    },
    Search {
        side: PaneSide,
        query: String,
    },
    Refresh(PaneSide),
    OpenTerminal(PaneSide),
    /// Opens a new terminal in a folder.
    OpenTerminalAt {
        side: PaneSide,
        path: String,
    },
    SelectLocal(PaneSide),
    SelectHost {
        side: PaneSide,
        host: Host,
    },
    RetryHost(PaneSide),
    ClosePane(PaneSide),
    ToggleLogs(PaneSide),
    CreateDir {
        side: PaneSide,
        parent_path: String,
        name: String,
    },
    Rename {
        side: PaneSide,
        old_path: String,
        new_name: String,
    },
    Delete {
        side: PaneSide,
        items: Vec<DeleteItem>,
    },
    Chmod {
        side: PaneSide,
        path: String,
        mode: u32,
    },
    CopyToTarget {
        from: PaneSide,
        entries: Vec<FileEntry>,
    },
    CopyWithTargetName {
        from: PaneSide,
        entry: FileEntry,
        target_name: String,
    },
    Preview {
        side: PaneSide,
        entry: FileEntry,
    },
    PreviewStep(isize),
    OpenTextEditor {
        side: PaneSide,
        entry: FileEntry,
    },
    SaveTextFile {
        side: PaneSide,
        path: String,
        content: String,
    },
    ToggleBookmark {
        side: PaneSide,
        path: String,
    },
    RemoveBookmark {
        side: PaneSide,
        path: String,
    },
    DropLocalFiles {
        target_side: PaneSide,
        paths: Vec<PathBuf>,
    },
    OpenWith {
        side: PaneSide,
        entry: FileEntry,
    },
    ReuploadDecision {
        local_path: PathBuf,
        choice: ReuploadChoice,
    },
}

pub(super) fn parse_perms_mode(perms: &str, is_dir: bool) -> u32 {
    let bytes = perms.as_bytes();
    if bytes.len() < 10 {
        return if is_dir { 0o755 } else { 0o644 };
    }
    let mut mode = 0u32;
    let flags = [
        (1, b'r', 0o400),
        (2, b'w', 0o200),
        (3, b'x', 0o100),
        (4, b'r', 0o040),
        (5, b'w', 0o020),
        (6, b'x', 0o010),
        (7, b'r', 0o004),
        (8, b'w', 0o002),
        (9, b'x', 0o001),
    ];
    for (idx, expected, bit) in flags {
        if bytes[idx] == expected {
            mode |= bit;
        }
    }
    mode
}

pub(super) fn unique_duplicate_name(name: &str, existing: &[FileEntry]) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, Some(e)),
        _ => (name, None),
    };
    for i in 1..1000 {
        let candidate = match ext {
            Some(e) => format!("{stem} ({i}).{e}"),
            None => format!("{stem} ({i})"),
        };
        if !existing.iter().any(|e| e.name == candidate) {
            return candidate;
        }
    }
    format!("{name}_copy")
}

fn is_windows_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        || path.starts_with(r"\\")
}

pub fn join_path(base: &str, child: &str) -> String {
    if is_windows_path(base) {
        let trimmed = base.trim_end_matches(['\\', '/']);
        format!("{trimmed}\\{child}")
    } else if base == "/" {
        format!("/{child}")
    } else {
        let trimmed = base.trim_end_matches('/');
        format!("{trimmed}/{child}")
    }
}

/// Turns what was typed or pasted in the path bar into a path: it may be quoted, escaped for a
/// shell, or relative to the open folder. `None` if there is nothing to open.
pub(super) fn typed_path(input: &str, base: &str) -> Option<String> {
    let mut text = input.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = text.strip_prefix(quote).and_then(|t| t.strip_suffix(quote)) {
            text = inner;
        }
    }
    let text = text.strip_prefix("file://").unwrap_or(text);
    let text = if text.contains('/') {
        text.replace("\\ ", " ")
    } else {
        text.to_string()
    };
    if text.is_empty() {
        return None;
    }
    let complete = text == "~"
        || text.starts_with("~/")
        || text.starts_with('/')
        || std::path::Path::new(&text).is_absolute();
    Some(if complete {
        text
    } else {
        join_path(base, &text)
    })
}

pub fn parent_path(path: &str) -> Option<String> {
    if is_windows_path(path) {
        let trimmed = path.trim_end_matches(['\\', '/']);
        if trimmed.len() <= 2 && trimmed.ends_with(':') {
            return None;
        }
        let idx = trimmed.rfind(['\\', '/'])?;
        let prefix = &trimmed[..idx];
        if prefix.len() == 2 && prefix.ends_with(':') {
            Some(format!("{prefix}\\"))
        } else {
            Some(prefix.to_string())
        }
    } else {
        let trimmed = path.trim_end_matches('/');
        if trimmed.is_empty() {
            return None;
        }
        match trimmed.rfind('/') {
            Some(0) => Some("/".to_string()),
            Some(idx) => Some(trimmed[..idx].to_string()),
            None => None,
        }
    }
}

pub fn breadcrumb_segments(path: &str) -> Vec<(String, String)> {
    if is_windows_path(path) {
        let normalized = path.replace('/', "\\");
        let mut out = Vec::new();
        let mut parts = normalized.split('\\').filter(|p| !p.is_empty());
        let Some(drive) = parts.next() else {
            return vec![(path.to_string(), path.to_string())];
        };
        let mut acc = format!("{drive}\\");
        out.push((drive.to_string(), acc.clone()));
        for part in parts {
            if !acc.ends_with('\\') {
                acc.push('\\');
            }
            acc.push_str(part);
            out.push((part.to_string(), acc.clone()));
        }
        return out;
    }
    if path == "/" || path.is_empty() {
        return vec![("/".to_string(), "/".to_string())];
    }
    let mut out = Vec::new();
    let mut acc = String::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        acc.push('/');
        acc.push_str(part);
        out.push((part.to_string(), acc.clone()));
    }
    if out.is_empty() {
        out.push(("/".to_string(), "/".to_string()));
    }
    out
}

/// Resolves a user-typed or pasted path from the editable address bar.
/// Supports `~`, `~/sub`, absolute paths (POSIX or Windows), and relative paths.
pub fn resolve_user_path(current: &str, home: Option<&str>, raw: &str, is_local: bool) -> String {
    let input = raw.trim().trim_matches('"');
    if input.is_empty() {
        return current.to_string();
    }
    if input == "~" {
        if let Some(h) = home {
            return h.to_string();
        }
        return "/".to_string();
    }
    if let Some(rest) = input
        .strip_prefix("~/")
        .or_else(|| input.strip_prefix("~\\"))
        && let Some(h) = home
    {
        return normalize_path(&join_path(h, rest), is_local);
    }
    if is_windows_path(input) {
        return normalize_path(input, true);
    }
    if input.starts_with('/') {
        return normalize_path(input, false);
    }
    // Relative path
    normalize_path(
        &join_path(current, input),
        is_local && is_windows_path(current),
    )
}

fn normalize_path(path: &str, windows_style: bool) -> String {
    if windows_style || is_windows_path(path) {
        let normalized = path.replace('/', "\\");
        let bytes = normalized.as_bytes();
        let (prefix, rest) = if bytes.len() >= 2 && bytes[1] == b':' {
            (&normalized[..2], &normalized[2..])
        } else {
            ("", normalized.as_str())
        };
        let mut stack: Vec<&str> = Vec::new();
        for part in rest.split('\\') {
            match part {
                "" | "." => {}
                ".." => {
                    stack.pop();
                }
                other => stack.push(other),
            }
        }
        if stack.is_empty() {
            if !prefix.is_empty() {
                format!("{prefix}\\")
            } else {
                "\\".to_string()
            }
        } else if !prefix.is_empty() {
            format!("{prefix}\\{}", stack.join("\\"))
        } else {
            stack.join("\\")
        }
    } else {
        let mut stack: Vec<&str> = Vec::new();
        for part in path.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    stack.pop();
                }
                other => stack.push(other),
            }
        }
        if stack.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", stack.join("/"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_helpers_handle_posix_paths() {
        assert_eq!(join_path("/", "home"), "/home");
        assert_eq!(join_path("/home/cleboost", "Code"), "/home/cleboost/Code");
        assert_eq!(join_path("/home/cleboost/", "Code"), "/home/cleboost/Code");

        assert_eq!(parent_path("/"), None);
        assert_eq!(parent_path("/home"), Some("/".to_string()));
        assert_eq!(parent_path("/home/cleboost"), Some("/home".to_string()));
        assert_eq!(parent_path("/home/cleboost/"), Some("/home".to_string()));

        assert_eq!(
            breadcrumb_segments("/home/cleboost"),
            vec![
                ("home".to_string(), "/home".to_string()),
                ("cleboost".to_string(), "/home/cleboost".to_string())
            ]
        );
        assert_eq!(
            breadcrumb_segments("/"),
            vec![("/".to_string(), "/".to_string())]
        );
    }

    #[test]
    fn path_helpers_handle_windows_and_user_input() {
        assert_eq!(join_path(r"C:\Users", "eduar"), r"C:\Users\eduar");
        assert_eq!(
            parent_path(r"C:\Users\eduar"),
            Some(r"C:\Users".to_string())
        );
        assert_eq!(parent_path(r"C:\Users"), Some(r"C:\".to_string()));
        assert_eq!(parent_path(r"C:\"), None);

        assert_eq!(
            breadcrumb_segments(r"C:\Users\eduar"),
            vec![
                ("C:".to_string(), r"C:\".to_string()),
                ("Users".to_string(), r"C:\Users".to_string()),
                ("eduar".to_string(), r"C:\Users\eduar".to_string()),
            ]
        );

        assert_eq!(
            resolve_user_path("/var/log", Some("/home/pi"), "~", false),
            "/home/pi"
        );
        assert_eq!(
            resolve_user_path("/var/log", Some("/home/pi"), "~/projects/../docs", false),
            "/home/pi/docs"
        );
        assert_eq!(
            resolve_user_path("/mnt/storage", Some("/home/pi"), "HVTM/ep04", false),
            "/mnt/storage/HVTM/ep04"
        );
        assert_eq!(
            resolve_user_path(
                "/mnt/storage",
                Some("/home/pi"),
                "  \"/etc/nginx\"  ",
                false
            ),
            "/etc/nginx"
        );
        assert_eq!(
            resolve_user_path(
                r"C:\Users\eduar",
                Some(r"C:\Users\eduar"),
                r"D:\Games\..",
                true
            ),
            r"D:\"
        );
    }

    #[test]
    fn text_editor_detection_matches_common_files() {
        assert!(can_edit_text(&dummy_entry("config.yml", false)));
        assert!(can_edit_text(&dummy_entry("Dockerfile", false)));
        assert!(can_edit_text(&dummy_entry(".env.local", false)));
        assert!(!can_edit_text(&dummy_entry("photo.jpg", false)));
        assert!(!can_edit_text(&dummy_entry("folder", true)));
    }

    fn dummy_entry(name: &str, is_dir: bool) -> FileEntry {
        FileEntry {
            name: name.to_string(),
            is_dir,
            size: if is_dir { None } else { Some(128) },
            modified: None,
            perms: if is_dir {
                "drwxr-xr-x".to_string()
            } else {
                "-rw-r--r--".to_string()
            },
            owner: None,
            group: None,
        }
    }

    #[test]
    fn panel_state_multi_selection_and_pruning() {
        let mut panel = PanelState::new("/tmp".to_string());
        panel.set_entries(vec![
            dummy_entry("a.txt", false),
            dummy_entry("b.txt", false),
            dummy_entry("c.txt", false),
        ]);

        panel.selected = Some("b.txt".to_string());
        panel.selected_items.insert("a.txt".to_string());
        panel.selected_items.insert("b.txt".to_string());

        assert!(panel.single_selected_entry().is_none());
        let sel_names: Vec<String> = panel
            .selected_entries()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert_eq!(sel_names, vec!["a.txt".to_string(), "b.txt".to_string()]);

        // Updating entries after deleting a.txt and b.txt prunes stale selection.
        panel.set_entries(vec![dummy_entry("c.txt", false)]);
        assert!(panel.selected_items.is_empty());
        assert!(panel.selected.is_none());
        assert!(panel.single_selected_entry().is_none());
        assert!(panel.selected_entries().is_empty());
    }
}
