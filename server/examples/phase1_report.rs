//! Phase 1 diagnostic: parse logs and print their computed metrics as JSON.
//!
//! Usage:
//!   cargo run --example phase1_report -- <log> [<log> ...]

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use serde_json::json;

use portwatch_server::metrics::compute_metrics;
use portwatch_server::parsers::parse_log;

fn main() -> ExitCode {
    let paths: Vec<String> = env::args().skip(1).collect();
    if paths.is_empty() {
        eprintln!("usage: phase1_report <log> [<log> ...]");
        return ExitCode::from(2);
    }

    let mut success = true;
    for path in paths {
        let path_ref = Path::new(&path);
        let bytes = match fs::read(path_ref) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("{path}: could not read file: {error}");
                success = false;
                continue;
            }
        };
        let hint = path_ref.file_name().and_then(|name| name.to_str());
        match parse_log(&bytes, hint) {
            Ok(parsed) => {
                let metrics = compute_metrics(&parsed);
                let report = json!({
                    "file": path,
                    "parser": parsed.parser,
                    "parser_version": parsed.parser_version,
                    "metadata": parsed.metadata,
                    "reported_benchmark": parsed.aggregate(),
                    "metrics": metrics,
                });
                match serde_json::to_string_pretty(&report) {
                    Ok(text) => println!("{text}"),
                    Err(error) => {
                        eprintln!("{path}: could not serialize report: {error}");
                        success = false;
                    }
                }
            }
            Err(failure) => {
                eprintln!("{path}: {failure}");
                success = false;
            }
        }
    }

    if success {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
