//! Online SQLite backups using `VACUUM INTO`.
//!
//! Backups are written into `BACKUP_DIR` with UTC names
//! `portwatch-YYYYMMDD-HHMMSS.db`. Existing files are never overwritten and
//! there is no automatic rotation or deletion. Each created snapshot is opened
//! read-only and checked with `PRAGMA integrity_check`.

use std::path::Path as StdPath;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection};
use tokio::fs;

use crate::app::AppState;
use crate::error::ApiError;

const BACKUP_PREFIX: &str = "portwatch-";
const BACKUP_SUFFIX: &str = ".db";

/// Convert a count of days since 1970-01-01 into a proleptic Gregorian date.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

fn utc_parts(time: SystemTime) -> (String, String, i64) {
    let duration = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = duration.as_secs();
    let millis = duration.subsec_millis() as i64;
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;
    let (year, month, day) = civil_from_days(days);
    let name = format!(
        "{BACKUP_PREFIX}{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}{BACKUP_SUFFIX}"
    );
    let iso = format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z");
    let created_at_ms = (secs as i64) * 1000 + millis;
    (name, iso, created_at_ms)
}

fn iso_from_ms(ms: i64) -> String {
    let secs = ms.div_euclid(1000).max(0) as u64;
    let time = UNIX_EPOCH + std::time::Duration::from_secs(secs);
    utc_parts(time).1
}

pub fn is_backup_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() != 28 {
        return false;
    }
    if !name.starts_with(BACKUP_PREFIX) || !name.ends_with(BACKUP_SUFFIX) {
        return false;
    }
    let middle = &name[BACKUP_PREFIX.len()..name.len() - BACKUP_SUFFIX.len()];
    let middle_bytes = middle.as_bytes();
    if middle_bytes.len() != 15 || middle_bytes[8] != b'-' {
        return false;
    }
    middle_bytes
        .iter()
        .enumerate()
        .all(|(index, byte)| index == 8 || byte.is_ascii_digit())
}

fn backup_dir(state: &AppState) -> &StdPath {
    &state.config.backup_dir
}

async fn check_integrity(path: &StdPath) -> Result<String, ApiError> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .create_if_missing(false);
    let mut connection = SqliteConnection::connect_with(&options)
        .await
        .map_err(|error| ApiError::internal("open backup for integrity check", error))?;
    let rows: Vec<String> = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_all(&mut connection)
        .await
        .map_err(|error| ApiError::internal("backup integrity_check", error))?;
    let _ = connection.close().await;
    if rows.len() == 1 && rows[0].eq_ignore_ascii_case("ok") {
        Ok("ok".to_string())
    } else {
        Ok(rows.join("; "))
    }
}

pub async fn create_backup(state: &AppState) -> Result<Value, ApiError> {
    let dir = backup_dir(state).to_path_buf();
    fs::create_dir_all(&dir)
        .await
        .map_err(|error| ApiError::internal("create backup dir", error))?;
    let (name, _, created_at_ms) = utc_parts(SystemTime::now());
    let path = dir.join(&name);
    if fs::try_exists(&path)
        .await
        .map_err(|error| ApiError::internal("check backup path", error))?
    {
        return Err(ApiError::conflict(
            "backup_exists",
            "a backup with this UTC timestamp already exists; retry in the next second",
        ));
    }
    let path_text = path
        .to_str()
        .ok_or_else(|| ApiError::internal("backup path", "backup path is not valid UTF-8"))?
        .to_string();
    sqlx::query("VACUUM INTO ?")
        .bind(&path_text)
        .execute(&state.pool)
        .await
        .map_err(|error| ApiError::internal("vacuum into backup", error))?;
    let integrity = check_integrity(&path).await?;
    let metadata = fs::metadata(&path)
        .await
        .map_err(|error| ApiError::internal("backup metadata", error))?;
    Ok(json!({
        "name": name,
        "size": metadata.len(),
        "integrity": integrity,
        "created_at_ms": created_at_ms,
        "created": iso_from_ms(created_at_ms),
    }))
}

pub async fn list_backups(state: &AppState) -> Result<Value, ApiError> {
    let dir = backup_dir(state);

    #[derive(Debug)]
    struct Entry {
        name: String,
        size: u64,
        created_at_ms: i64,
        created: String,
    }

    let mut entries = Vec::new();
    match fs::read_dir(dir).await {
        Ok(mut reader) => {
            while let Some(entry) = reader
                .next_entry()
                .await
                .map_err(|error| ApiError::internal("read backup dir", error))?
            {
                let name = entry.file_name().to_string_lossy().to_string();
                if !is_backup_name(&name) {
                    continue;
                }
                let metadata = match entry.metadata().await {
                    Ok(metadata) => metadata,
                    Err(_) => continue,
                };
                if !metadata.is_file() {
                    continue;
                }
                let modified = metadata.modified().ok();
                let created_at_ms = modified
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|duration| duration.as_millis() as i64)
                    .unwrap_or(0);
                entries.push(Entry {
                    name,
                    size: metadata.len(),
                    created_at_ms,
                    created: iso_from_ms(created_at_ms),
                });
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(ApiError::internal("read backup dir", error)),
    }
    entries.sort_by(|left, right| right.name.cmp(&left.name));
    let backups: Vec<Value> = entries
        .into_iter()
        .map(|entry| {
            json!({
                "name": entry.name,
                "size": entry.size,
                "created": entry.created,
                "created_at_ms": entry.created_at_ms,
            })
        })
        .collect();
    Ok(json!({ "backups": backups }))
}

pub async fn download_backup(state: &AppState, name: &str) -> Result<Response, ApiError> {
    if !is_backup_name(name) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "invalid_backup_name",
            "backup name must match portwatch-YYYYMMDD-HHMMSS.db",
        ));
    }
    let path = backup_dir(state).join(name);
    let bytes = match fs::read(&path).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(ApiError::not_found("backup", name));
        }
        Err(error) => return Err(ApiError::internal("read backup", error)),
    };
    let length = bytes.len();
    let response = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/vnd.sqlite3")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        )
        .header(header::CONTENT_LENGTH, length.to_string())
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_names_are_strict() {
        assert!(is_backup_name("portwatch-20261216-123456.db"));
        assert!(!is_backup_name("portwatch-20261216-123456.db.bak"));
        assert!(!is_backup_name("../portwatch-20261216-123456.db"));
        assert!(!is_backup_name("portwatch-2026121-123456.db"));
        assert!(!is_backup_name("portwatch-20261216-12345a.db"));
        assert!(!is_backup_name("evil.db"));
    }

    #[test]
    fn utc_formatting_is_stable() {
        let time = UNIX_EPOCH + std::time::Duration::from_secs(1_797_379_200);
        let (name, iso, _) = utc_parts(time);
        assert_eq!(name, "portwatch-20261216-000000.db");
        assert_eq!(iso, "2026-12-16T00:00:00Z");
    }
}
