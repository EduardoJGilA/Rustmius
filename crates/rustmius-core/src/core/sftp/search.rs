//! Finding files by name in a folder and everything below it.

use crate::repaint::Repaint;
use russh_sftp::client::SftpSession;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, Weak};
use tokio::task::JoinSet;

const MAX_HITS: usize = 500;
/// Folders listed at once. Each one costs a few round trips to the server.
const PARALLEL: usize = 8;
/// Not real files, and endless to walk.
const VIRTUAL: [&str; 3] = ["/proc", "/sys", "/dev"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
}

#[derive(Debug, Default)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    pub done: bool,
    /// There were more matches than are worth showing.
    pub truncated: bool,
}

#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub root: String,
    pub query: String,
    /// Whether to look at names starting with a dot, and inside those folders.
    pub hidden: bool,
    /// Where to put what is found. The search stops once nobody else holds this.
    pub results: Weak<Mutex<SearchResults>>,
}

impl SearchRequest {
    /// Stores the matches of one folder and returns the folders to continue with, or `None` if
    /// the search is over.
    fn take(&self, entries: Vec<SearchHit>, ctx: &Repaint) -> Option<Vec<String>> {
        let results = self.results.upgrade()?;
        // Typing *.png is common, and this already matches any part of the name.
        let query = self.query.trim().trim_matches('*').to_lowercase();
        let mut folders = Vec::new();
        let mut results = results.lock().unwrap_or_else(|e| e.into_inner());
        for entry in entries {
            if !self.hidden && entry.name.starts_with('.') {
                continue;
            }
            if entry.is_dir && !VIRTUAL.contains(&entry.path.as_str()) {
                folders.push(entry.path.clone());
            }
            if entry.name.to_lowercase().contains(&query) {
                if results.hits.len() == MAX_HITS {
                    results.truncated = true;
                    return None;
                }
                results.hits.push(entry);
                ctx.request_repaint();
            }
        }
        Some(folders)
    }

    fn finish(&self, ctx: &Repaint) {
        if let Some(results) = self.results.upgrade() {
            results.lock().unwrap_or_else(|e| e.into_inner()).done = true;
            ctx.request_repaint();
        }
    }
}

pub(crate) async fn search_remote(sftp: Arc<SftpSession>, request: SearchRequest, ctx: Repaint) {
    let mut queue = VecDeque::from([request.root.clone()]);
    let mut listings = JoinSet::new();
    loop {
        while listings.len() < PARALLEL
            && let Some(dir) = queue.pop_front()
        {
            let sftp = sftp.clone();
            listings.spawn(async move {
                // Folders without permission are skipped, as `find` does.
                let Ok(entries) = sftp.read_dir(dir).await else {
                    return Vec::new();
                };
                entries
                    .map(|e| SearchHit {
                        path: e.path(),
                        name: e.file_name(),
                        // Links are not followed: they can form loops.
                        is_dir: e.file_type().is_dir(),
                    })
                    .collect()
            });
        }
        let Some(entries) = listings.join_next().await else {
            break;
        };
        match request.take(entries.unwrap_or_default(), &ctx) {
            Some(folders) => queue.extend(folders),
            None => break,
        }
    }
    request.finish(&ctx);
}

/// Blocks until the search ends: call it from its own thread.
pub fn search_local(request: SearchRequest, ctx: Repaint) {
    let mut queue = VecDeque::from([PathBuf::from(&request.root)]);
    while let Some(dir) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let entries = entries
            .flatten()
            .map(|e| SearchHit {
                path: e.path().to_string_lossy().into_owned(),
                name: e.file_name().to_string_lossy().into_owned(),
                is_dir: e.file_type().is_ok_and(|t| t.is_dir()),
            })
            .collect();
        match request.take(entries, &ctx) {
            Some(folders) => queue.extend(folders.into_iter().map(PathBuf::from)),
            None => break,
        }
    }
    request.finish(&ctx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_files_below_a_folder() {
        let root = std::env::temp_dir().join(format!("rustmius-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        for file in ["a/b/Photo.PNG", "a/note.txt", ".hidden/x.png"] {
            std::fs::write(root.join(file), "").unwrap();
        }
        let search = |query: &str, hidden| {
            let results = Arc::new(Mutex::new(SearchResults::default()));
            let request = SearchRequest {
                root: root.to_string_lossy().into_owned(),
                query: query.into(),
                hidden,
                results: Arc::downgrade(&results),
            };
            search_local(request, Repaint::default());
            let results = results.lock().unwrap();
            assert!(results.done && !results.truncated);
            let mut names: Vec<_> = results.hits.iter().map(|h| h.name.clone()).collect();
            names.sort();
            names
        };
        assert_eq!(search("*.png", false), ["Photo.PNG"]);
        assert_eq!(search("png", true), ["Photo.PNG", "x.png"]);
        assert_eq!(search("b", false), ["b"]);
        assert!(search("missing", true).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }
}
