//! `GET /api/search?q=` over notes, catalogue names, tester notes and scenes.
//!
//! Uses SQLite `LIKE` with explicit wildcard escaping (`%`, `_`, `\`) so user
//! input cannot act as a wildcard search. No schema migration or FTS table is
//! used. Results are typed and capped at 50.

use serde_json::{Value, json};
use sqlx::{Row, SqlitePool};

use crate::error::{ApiError, field_issue};

pub const MAX_RESULTS: usize = 50;

fn like_pattern(query: &str) -> String {
    let mut escaped = String::with_capacity(query.len() + 2);
    escaped.push('%');
    for ch in query.chars() {
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '%' => escaped.push_str("\\%"),
            '_' => escaped.push_str("\\_"),
            other => escaped.push(other),
        }
    }
    escaped.push('%');
    escaped
}

/// Build a plain-text excerpt around the first case-insensitive match.
pub fn snippet(text: &str, query: &str, radius_before: usize, radius_after: usize) -> String {
    let collapsed: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        return String::new();
    }
    let haystack = collapsed.to_ascii_lowercase();
    let needle = query.to_ascii_lowercase();
    let match_byte = haystack.find(&needle).unwrap_or(0);
    let match_chars = collapsed[..match_byte].chars().count();
    let total_chars = collapsed.chars().count();
    let needle_chars = query.chars().count();
    let start_char = match_chars.saturating_sub(radius_before);
    let end_char = (match_chars + needle_chars + radius_after).min(total_chars);

    let excerpt: String = collapsed
        .chars()
        .skip(start_char)
        .take(end_char.saturating_sub(start_char))
        .collect();
    let mut out = String::new();
    if start_char > 0 {
        out.push('…');
    }
    out.push_str(&excerpt);
    if end_char < total_chars {
        out.push('…');
    }
    out
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    haystack
        .to_ascii_lowercase()
        .contains(&needle.to_ascii_lowercase())
}

pub async fn search_json(pool: &SqlitePool, raw_query: &str) -> Result<Value, ApiError> {
    let query = raw_query.trim();
    if query.chars().count() < 2 {
        return Err(ApiError::validation(vec![field_issue(
            "/q",
            "too_short",
            "search query must be at least 2 characters",
        )]));
    }
    let pattern = like_pattern(query);
    let mut results: Vec<Value> = Vec::new();

    // Notes (title and body).
    let note_rows = sqlx::query(
        "SELECT n.id, n.build_id, n.port_id, n.title, n.body_markdown, n.created_at_ms, \
                g.title AS game_title, p.name AS port_name \
         FROM notes n \
         JOIN ports p ON p.id = n.port_id \
         JOIN games g ON g.id = p.game_id \
         WHERE n.title LIKE ? ESCAPE '\\' OR n.body_markdown LIKE ? ESCAPE '\\' \
         ORDER BY n.created_at_ms DESC, n.id DESC LIMIT 50",
    )
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(pool)
    .await
    .map_err(|error| ApiError::internal("search notes", error))?;
    for row in note_rows {
        let id: i64 = row.get("id");
        let build_id: Option<i64> = row.get("build_id");
        let port_id: i64 = row.get("port_id");
        let title: String = row.get("title");
        let body: String = row.get("body_markdown");
        let game_title: String = row.get("game_title");
        let port_name: String = row.get("port_name");
        let (field, source) = if contains_ci(&title, query) {
            ("title", title.as_str())
        } else {
            ("body_markdown", body.as_str())
        };
        let href = match build_id {
            Some(build_id) => format!("/builds/{build_id}#note-{id}"),
            None => format!("/ports/{port_id}"),
        };
        results.push(json!({
            "type": "note",
            "id": id,
            "title": title,
            "snippet": snippet(source, query, 50, 100),
            "match_field": field,
            "href": href,
            "context": {
                "game": game_title,
                "port": port_name,
                "build_id": build_id,
            },
            "created_at_ms": row.get::<i64, _>("created_at_ms"),
        }));
    }

    // Games (name / slug).
    let game_rows = sqlx::query(
        "SELECT id, slug, title FROM games \
         WHERE title LIKE ? ESCAPE '\\' OR slug LIKE ? ESCAPE '\\' \
         ORDER BY title COLLATE NOCASE ASC, id ASC LIMIT 50",
    )
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(pool)
    .await
    .map_err(|error| ApiError::internal("search games", error))?;
    for row in game_rows {
        let id: i64 = row.get("id");
        let slug: String = row.get("slug");
        let title: String = row.get("title");
        let source = if contains_ci(&title, query) {
            title.as_str()
        } else {
            slug.as_str()
        };
        results.push(json!({
            "type": "game",
            "id": id,
            "title": title,
            "snippet": snippet(source, query, 40, 80),
            "match_field": if contains_ci(&title, query) { "title" } else { "slug" },
            "href": "/games",
            "context": { "slug": slug },
        }));
    }

    // Ports (name / slug).
    let port_rows = sqlx::query(
        "SELECT p.id, p.slug, p.name, p.game_id, g.title AS game_title \
         FROM ports p JOIN games g ON g.id = p.game_id \
         WHERE p.name LIKE ? ESCAPE '\\' OR p.slug LIKE ? ESCAPE '\\' \
         ORDER BY p.name COLLATE NOCASE ASC, p.id ASC LIMIT 50",
    )
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(pool)
    .await
    .map_err(|error| ApiError::internal("search ports", error))?;
    for row in port_rows {
        let id: i64 = row.get("id");
        let slug: String = row.get("slug");
        let name: String = row.get("name");
        let game_title: String = row.get("game_title");
        let source = if contains_ci(&name, query) {
            name.as_str()
        } else {
            slug.as_str()
        };
        results.push(json!({
            "type": "port",
            "id": id,
            "title": name,
            "snippet": snippet(source, query, 40, 80),
            "match_field": if contains_ci(&name, query) { "name" } else { "slug" },
            "href": format!("/ports/{id}"),
            "context": { "game": game_title, "slug": slug },
        }));
    }

    // Builds (latest revision version / commit).
    let build_rows = sqlx::query(
        "SELECT b.id, b.port_id, br.version, br.commit_ref, \
                p.name AS port_name, g.title AS game_title \
         FROM builds b \
         JOIN build_revisions br ON br.id = ( \
             SELECT br2.id FROM build_revisions br2 \
             WHERE br2.build_id = b.id ORDER BY br2.revision_no DESC LIMIT 1 \
         ) \
         JOIN ports p ON p.id = b.port_id \
         JOIN games g ON g.id = p.game_id \
         WHERE br.version LIKE ? ESCAPE '\\' \
            OR COALESCE(br.commit_ref, '') LIKE ? ESCAPE '\\' \
         ORDER BY b.id DESC LIMIT 50",
    )
    .bind(&pattern)
    .bind(&pattern)
    .fetch_all(pool)
    .await
    .map_err(|error| ApiError::internal("search builds", error))?;
    for row in build_rows {
        let id: i64 = row.get("id");
        let version: String = row.get("version");
        let commit: Option<String> = row.get("commit_ref");
        let game_title: String = row.get("game_title");
        let port_name: String = row.get("port_name");
        let version_matches = contains_ci(&version, query);
        let source = if version_matches {
            version.clone()
        } else {
            commit.clone().unwrap_or_default()
        };
        results.push(json!({
            "type": "build",
            "id": id,
            "title": format!("Build #{id} · {version}"),
            "snippet": snippet(&source, query, 40, 80),
            "match_field": if version_matches { "version" } else { "commit" },
            "href": format!("/builds/{id}"),
            "context": {
                "game": game_title,
                "port": port_name,
                "port_id": row.get::<i64, _>("port_id"),
                "commit": commit,
            },
        }));
    }

    // Tester notes from the latest revision of each run.
    let tester_rows = sqlx::query(
        "SELECT r.id AS run_id, rr.tester_notes, p.name AS port_name, g.title AS game_title \
         FROM runs r \
         JOIN run_revisions rr ON rr.id = ( \
             SELECT rr2.id FROM run_revisions rr2 \
             WHERE rr2.run_id = r.id ORDER BY rr2.revision_no DESC LIMIT 1 \
         ) \
         JOIN builds b ON b.id = r.build_id \
         JOIN ports p ON p.id = b.port_id \
         JOIN games g ON g.id = p.game_id \
         WHERE rr.tester_notes LIKE ? ESCAPE '\\' \
         ORDER BY r.id DESC LIMIT 50",
    )
    .bind(&pattern)
    .fetch_all(pool)
    .await
    .map_err(|error| ApiError::internal("search tester notes", error))?;
    for row in tester_rows {
        let run_id: i64 = row.get("run_id");
        let notes: String = row.get("tester_notes");
        results.push(json!({
            "type": "tester_note",
            "id": run_id,
            "title": format!("Run #{run_id} tester notes"),
            "snippet": snippet(&notes, query, 50, 100),
            "match_field": "tester_notes",
            "href": format!("/runs/{run_id}"),
            "context": {
                "game": row.get::<String, _>("game_title"),
                "port": row.get::<String, _>("port_name"),
            },
        }));
    }

    // Run scene strings from the latest revision of each run.
    let scene_rows = sqlx::query(
        "SELECT r.id AS run_id, rr.scene, p.name AS port_name, g.title AS game_title \
         FROM runs r \
         JOIN run_revisions rr ON rr.id = ( \
             SELECT rr2.id FROM run_revisions rr2 \
             WHERE rr2.run_id = r.id ORDER BY rr2.revision_no DESC LIMIT 1 \
         ) \
         JOIN builds b ON b.id = r.build_id \
         JOIN ports p ON p.id = b.port_id \
         JOIN games g ON g.id = p.game_id \
         WHERE rr.scene LIKE ? ESCAPE '\\' \
         ORDER BY r.id DESC LIMIT 50",
    )
    .bind(&pattern)
    .fetch_all(pool)
    .await
    .map_err(|error| ApiError::internal("search scenes", error))?;
    for row in scene_rows {
        let run_id: i64 = row.get("run_id");
        let scene: String = row.get("scene");
        results.push(json!({
            "type": "run_scene",
            "id": run_id,
            "title": format!("Run #{run_id} scene"),
            "snippet": snippet(&scene, query, 50, 100),
            "match_field": "scene",
            "href": format!("/runs/{run_id}"),
            "context": {
                "game": row.get::<String, _>("game_title"),
                "port": row.get::<String, _>("port_name"),
            },
        }));
    }

    results.truncate(MAX_RESULTS);
    Ok(json!({
        "query": query,
        "count": results.len(),
        "results": results,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_characters_are_escaped() {
        assert_eq!(like_pattern("50%_a\\b"), "%50\\%\\_a\\\\b%");
    }

    #[test]
    fn snippets_center_on_match_and_collapse_whitespace() {
        let text = "alpha   beta GAMMA delta epsilon";
        let out = snippet(text, "gamma", 5, 5);
        assert!(out.contains("GAMMA"), "{out}");
        assert!(out.starts_with('…'), "{out}");
        assert!(out.ends_with('…'), "{out}");
    }
}
