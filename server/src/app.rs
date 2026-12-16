//! Axum application state and router construction.

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use sqlx::SqlitePool;

use crate::api;
use crate::config::Config;
use crate::web;

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: Arc<Config>,
}

impl AppState {
    pub fn new(pool: SqlitePool, config: Config) -> Self {
        Self {
            pool,
            config: Arc::new(config),
        }
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/overview", get(api::get_overview))
        .route("/api/games", get(api::get_games).post(api::post_game))
        .route("/api/ports", post(api::post_port))
        .route("/api/builds", get(api::get_builds))
        .route("/api/builds/{id}", get(api::get_build))
        .route("/api/builds/{id}/snapshots", post(api::post_build_snapshot))
        .route("/api/builds/{id}/notes", post(api::post_build_note))
        .route("/api/runs/{id}", get(api::get_run))
        .route("/api/runs/{id}/series", get(api::get_run_series))
        .route("/api/runs/{id}/revisions", post(api::post_run_revision))
        .route("/api/compare", get(api::get_compare))
        .route("/api/activity", get(api::get_activity))
        .route("/api/method", get(api::get_method))
        .route("/api/imports", get(api::get_imports).post(api::post_import))
        .route("/api/imports/{id}", get(api::get_import))
        .route(
            "/api/imports/{id}/complete",
            post(api::post_complete_import),
        )
        .fallback(web::serve)
        .method_not_allowed_fallback(api::fallback_method_not_allowed)
        .with_state(state)
}
