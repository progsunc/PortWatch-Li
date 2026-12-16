//! Polling watched-folder importer.
//!
//! The watcher is strictly read-only on `WATCH_DIR`: it never moves, renames,
//! modifies or deletes watched files. A candidate is read only after its size
//! and mtime have been unchanged across two consecutive scans. Files are
//! tracked by canonical path and SHA-256 in `watched_files`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::SqlitePool;
use tokio::task::JoinHandle;
use tokio::time::sleep;

use crate::imports::{WatcherOutcome, ingest_watched_file, sha256_hex};
use crate::util::system_time_ms;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub scanned: usize,
    pub stable: usize,
    pub staged: usize,
    pub duplicate: usize,
    pub rejected: usize,
    pub skipped_watched: usize,
    pub skipped_symlink_escape: usize,
    pub read_errors: usize,
    pub import_ids: Vec<i64>,
}

pub struct Watcher {
    pending: HashMap<PathBuf, (u64, i64)>,
}

impl Default for Watcher {
    fn default() -> Self {
        Self::new()
    }
}

impl Watcher {
    pub fn new() -> Self {
        Self {
            pending: HashMap::new(),
        }
    }

    /// Perform one scan of the watched folder. Errors on individual files are
    /// counted and skipped; they never abort the scan or the polling task.
    pub async fn scan_once(&mut self, pool: &SqlitePool, watch_dir: &Path) -> ScanReport {
        let mut report = ScanReport::default();
        let root = match tokio::fs::canonicalize(watch_dir).await {
            Ok(root) => root,
            Err(error) => {
                eprintln!("watcher: cannot canonicalize WATCH_DIR: {}", error.kind());
                report.read_errors += 1;
                return report;
            }
        };
        let root_metadata = match tokio::fs::metadata(&root).await {
            Ok(metadata) if metadata.is_dir() => metadata,
            _ => {
                eprintln!("watcher: WATCH_DIR is not a readable directory");
                report.read_errors += 1;
                return report;
            }
        };
        let _ = root_metadata;

        let files = collect_candidates(&root, &mut report).await;
        report.scanned = files.len();
        let mut present: HashSet<PathBuf> = HashSet::new();

        for (canonical_path, entry_extension_ok) in files {
            if !entry_extension_ok {
                continue;
            }
            present.insert(canonical_path.clone());
            let metadata = match tokio::fs::metadata(&canonical_path).await {
                Ok(metadata) if metadata.is_file() => metadata,
                _ => {
                    report.read_errors += 1;
                    continue;
                }
            };
            let size = metadata.len();
            let modified_at_ms = metadata.modified().map(system_time_ms).unwrap_or(0);
            let signature = (size, modified_at_ms);

            if self.pending.get(&canonical_path).copied() != Some(signature) {
                self.pending.insert(canonical_path.clone(), signature);
                continue;
            }

            report.stable += 1;
            let bytes = match tokio::fs::read(&canonical_path).await {
                Ok(bytes) => bytes,
                Err(_) => {
                    report.read_errors += 1;
                    continue;
                }
            };
            // Guard against a file changing while it was being read.
            let after = match tokio::fs::metadata(&canonical_path).await {
                Ok(metadata) if metadata.is_file() => {
                    let after_size = metadata.len();
                    let after_mtime = metadata.modified().map(system_time_ms).unwrap_or(0);
                    (after_size, after_mtime)
                }
                _ => {
                    report.read_errors += 1;
                    continue;
                }
            };
            if after != signature {
                self.pending.insert(canonical_path.clone(), after);
                continue;
            }

            let sha256 = sha256_hex(&bytes);
            let path_text = canonical_path.to_string_lossy().to_string();
            let watched_sha: Option<Option<String>> =
                sqlx::query_scalar("SELECT sha256 FROM watched_files WHERE path = ?")
                    .bind(&path_text)
                    .fetch_optional(pool)
                    .await
                    .ok()
                    .flatten();
            if let Some(Some(recorded)) = watched_sha
                && recorded == sha256
            {
                report.skipped_watched += 1;
                continue;
            }

            let filename = canonical_path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("watched.log");
            let size_i64 = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
            match ingest_watched_file(pool, &path_text, filename, size_i64, modified_at_ms, &bytes)
                .await
            {
                Ok(outcome) => match outcome {
                    WatcherOutcome::Staged { import_id } => {
                        report.staged += 1;
                        report.import_ids.push(import_id);
                    }
                    WatcherOutcome::Duplicate { import_id } => {
                        report.duplicate += 1;
                        report.import_ids.push(import_id);
                    }
                    WatcherOutcome::Rejected { import_id } => {
                        report.rejected += 1;
                        report.import_ids.push(import_id);
                    }
                },
                Err(_) => {
                    report.read_errors += 1;
                }
            }
        }

        self.pending.retain(|path, _| present.contains(path));
        report
    }
}

fn has_watched_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            extension.eq_ignore_ascii_case("csv") || extension.eq_ignore_ascii_case("json")
        })
        .unwrap_or(false)
}

async fn collect_candidates(root: &Path, report: &mut ScanReport) -> Vec<(PathBuf, bool)> {
    let mut stack = vec![root.to_path_buf()];
    let mut visited_dirs: HashSet<PathBuf> = HashSet::new();
    let mut files: BTreeSet<PathBuf> = BTreeSet::new();
    let mut extension_ok: HashMap<PathBuf, bool> = HashMap::new();

    while let Some(dir) = stack.pop() {
        let canonical_dir = match tokio::fs::canonicalize(&dir).await {
            Ok(path) if path.starts_with(root) => path,
            _ => continue,
        };
        if !visited_dirs.insert(canonical_dir.clone()) {
            continue;
        }
        let mut entries = match tokio::fs::read_dir(&canonical_dir).await {
            Ok(entries) => entries,
            Err(_) => {
                report.read_errors += 1;
                continue;
            }
        };
        loop {
            let entry = match entries.next_entry().await {
                Ok(Some(entry)) => entry,
                Ok(None) => break,
                Err(_) => {
                    report.read_errors += 1;
                    break;
                }
            };
            let path = entry.path();
            let file_type = match entry.file_type().await {
                Ok(file_type) => file_type,
                Err(_) => {
                    report.read_errors += 1;
                    continue;
                }
            };
            if file_type.is_symlink() {
                let canonical = match tokio::fs::canonicalize(&path).await {
                    Ok(canonical) => canonical,
                    Err(_) => {
                        report.read_errors += 1;
                        continue;
                    }
                };
                if !canonical.starts_with(root) {
                    report.skipped_symlink_escape += 1;
                    continue;
                }
                match tokio::fs::metadata(&canonical).await {
                    Ok(metadata) if metadata.is_dir() => stack.push(canonical),
                    Ok(metadata) if metadata.is_file() => {
                        let ok = has_watched_extension(&path) || has_watched_extension(&canonical);
                        extension_ok.insert(canonical.clone(), ok);
                        files.insert(canonical);
                    }
                    _ => {}
                }
            } else if file_type.is_dir() {
                stack.push(path);
            } else if file_type.is_file() {
                let canonical = match tokio::fs::canonicalize(&path).await {
                    Ok(canonical) if canonical.starts_with(root) => canonical,
                    _ => continue,
                };
                let ok = has_watched_extension(&canonical);
                extension_ok.insert(canonical.clone(), ok);
                files.insert(canonical);
            }
        }
    }

    files
        .into_iter()
        .map(|path| {
            let ok = extension_ok.get(&path).copied().unwrap_or(false);
            (path, ok)
        })
        .filter(|(_, ok)| *ok)
        .collect()
}

pub fn spawn_watcher(pool: SqlitePool, watch_dir: PathBuf, poll_seconds: u64) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut watcher = Watcher::new();
        loop {
            let report = watcher.scan_once(&pool, &watch_dir).await;
            if report.staged > 0 || report.duplicate > 0 || report.rejected > 0 {
                eprintln!(
                    "watcher: scan complete: {} staged, {} duplicate, {} rejected",
                    report.staged, report.duplicate, report.rejected
                );
            }
            sleep(Duration::from_secs(poll_seconds.max(1))).await;
        }
    })
}
