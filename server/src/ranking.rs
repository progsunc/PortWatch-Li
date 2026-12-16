//! Build ranking grouped by measurement method and present-leaf set.
//!
//! Builds are only ranked against builds whose representative run has the same
//! metric method set and the exact same present score leaves. Builds whose
//! evidence is BuildWatch-reported only are emitted in a separate group list
//! that clients render below measured builds, never mixed with them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};
use sqlx::SqlitePool;

use crate::api::metric_entries;
use crate::error::ApiError;
use crate::repo::{LoadedBuild, LoadedRun, load_build};

fn run_method(run: &LoadedRun) -> String {
    let methods: BTreeSet<&'static str> = metric_entries(&run.latest().analysis.document.metrics)
        .into_iter()
        .filter_map(|entry| entry.value.map(|tagged| tagged.method.key()))
        .collect();
    match methods.len() {
        0 => "unknown".to_string(),
        1 => methods.into_iter().next().unwrap_or("unknown").to_string(),
        _ => "mixed".to_string(),
    }
}

fn present_leaves(run: &LoadedRun) -> Vec<String> {
    run.latest()
        .analysis
        .document
        .score
        .leaves
        .iter()
        .filter(|leaf| leaf.present)
        .map(|leaf| leaf.id.key().to_string())
        .collect()
}

fn build_has_measured_run(build: &LoadedBuild) -> bool {
    build
        .runs
        .iter()
        .any(|run| run_method(run) == "log_measured")
}

fn build_has_reported_run(build: &LoadedBuild) -> bool {
    build
        .runs
        .iter()
        .any(|run| run_method(run) == "buildwatch_reported")
}

fn build_entry(build: &LoadedBuild, run: &LoadedRun, rank: usize) -> Value {
    let score = &run.latest().analysis.document.score;
    json!({
        "rank": rank,
        "build_id": build.id,
        "run_id": run.id,
        "version": build.revisions.last().map(|revision| revision.version.clone()),
        "composite_score": score.composite_score,
        "confidence": score.confidence.level,
        "verified": run.verified(),
        "method": run_method(run),
        "present_leaves": present_leaves(run),
    })
}

fn group_builds(builds: &[&LoadedBuild]) -> (Vec<Value>, Vec<Value>, Vec<Value>) {
    // group key: (method, present_leaves joined)
    let mut groups: BTreeMap<(String, String), Vec<(&LoadedBuild, &LoadedRun)>> = BTreeMap::new();
    for build in builds {
        let Some(run) = build.representative_run() else {
            continue;
        };
        let method = run_method(run);
        let leaves = present_leaves(run);
        groups
            .entry((method, leaves.join(",")))
            .or_default()
            .push((build, run));
    }

    let mut measured = Vec::new();
    let mut reported = Vec::new();
    let mut other = Vec::new();

    for ((method, _), mut members) in groups {
        members.sort_by(|(left_build, left_run), (right_build, right_run)| {
            let left_score = left_run
                .latest()
                .analysis
                .document
                .score
                .composite_score
                .unwrap_or(f64::NEG_INFINITY);
            let right_score = right_run
                .latest()
                .analysis
                .document
                .score
                .composite_score
                .unwrap_or(f64::NEG_INFINITY);
            right_score
                .total_cmp(&left_score)
                .then_with(|| left_build.id.cmp(&right_build.id))
        });

        let ranked: Vec<Value> = members
            .iter()
            .enumerate()
            .map(|(index, (build, run))| build_entry(build, run, index + 1))
            .collect();
        let leaves = present_leaves(members[0].1);
        let group_json = json!({
            "method": method,
            "present_leaves": leaves,
            "builds": ranked,
        });

        // A build is BuildWatch-reported-only when every run it has is
        // reported data (i.e. it has no measured run). Those are always kept
        // apart from measured rankings and emitted after them.
        let all_reported_only = members
            .iter()
            .all(|(build, _)| !build_has_measured_run(build) && build_has_reported_run(build));
        if method == "log_measured" {
            measured.push(group_json);
        } else if method == "buildwatch_reported" || all_reported_only {
            reported.push(group_json);
        } else {
            other.push(group_json);
        }
    }

    (measured, reported, other)
}

pub async fn ranking_json(pool: &SqlitePool) -> Result<Value, ApiError> {
    let build_ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM builds ORDER BY id ASC")
        .fetch_all(pool)
        .await
        .map_err(|error| ApiError::internal("ranking build ids", error))?;
    let mut builds = Vec::new();
    for id in build_ids {
        if let Some(build) = load_build(pool, id).await? {
            builds.push(build);
        }
    }

    // Group builds by port, preserving metadata from the first build.
    let mut by_port: BTreeMap<i64, Vec<&LoadedBuild>> = BTreeMap::new();
    for build in &builds {
        by_port.entry(build.port_id).or_default().push(build);
    }

    let mut ports = Vec::new();
    for (_, port_builds) in by_port {
        let first = port_builds[0];
        let (measured_groups, reported_only_groups, other_groups) = group_builds(&port_builds);
        ports.push(json!({
            "port": {
                "id": first.port_id,
                "slug": first.port_slug,
                "name": first.port_name,
            },
            "game": {
                "id": first.game_id,
                "slug": first.game_slug,
                "title": first.game_title,
            },
            "measured_groups": measured_groups,
            "reported_only_groups": reported_only_groups,
            "other_groups": other_groups,
        }));
    }

    ports.sort_by(|left, right| {
        let left_game = left["game"]["title"].as_str().unwrap_or("");
        let right_game = right["game"]["title"].as_str().unwrap_or("");
        left_game
            .to_ascii_lowercase()
            .cmp(&right_game.to_ascii_lowercase())
            .then_with(|| {
                left["port"]["name"]
                    .as_str()
                    .unwrap_or("")
                    .to_ascii_lowercase()
                    .cmp(
                        &right["port"]["name"]
                            .as_str()
                            .unwrap_or("")
                            .to_ascii_lowercase(),
                    )
            })
            .then_with(|| {
                left["port"]["id"]
                    .as_i64()
                    .cmp(&right["port"]["id"].as_i64())
            })
    });

    Ok(json!({ "ports": ports }))
}
