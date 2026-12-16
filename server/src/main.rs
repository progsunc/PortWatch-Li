use std::process::ExitCode;

use portwatch_server::app::{AppState, router};
use portwatch_server::config::Config;
use portwatch_server::db::open_from_url;
use portwatch_server::watcher::spawn_watcher;

#[tokio::main]
async fn main() -> ExitCode {
    let config = match Config::from_env() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("configuration error: {error}");
            return ExitCode::from(2);
        }
    };

    let pool = match open_from_url(&config.database_url).await {
        Ok(pool) => pool,
        Err(error) => {
            eprintln!("database startup error: {error}");
            return ExitCode::from(3);
        }
    };

    let watcher_handle = config
        .watch_dir
        .clone()
        .map(|watch_dir| spawn_watcher(pool.clone(), watch_dir, config.poll_seconds));

    let listener = match tokio::net::TcpListener::bind(config.bind).await {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("could not bind {}: {error}", config.bind);
            return ExitCode::from(4);
        }
    };
    let local_addr = match listener.local_addr() {
        Ok(addr) => addr,
        Err(error) => {
            eprintln!("could not determine bound address: {error}");
            return ExitCode::from(4);
        }
    };
    println!("PortWatch listening on http://{local_addr}");

    let state = AppState::new(pool, config);
    let app = router(state);
    let result = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await;

    if let Some(handle) = watcher_handle {
        handle.abort();
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("server error: {error}");
            ExitCode::from(1)
        }
    }
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
