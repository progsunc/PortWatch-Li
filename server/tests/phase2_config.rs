use std::collections::HashMap;
use std::path::PathBuf;

use portwatch_server::config::Config;

fn config_from(pairs: &[(&str, &str)]) -> Result<Config, String> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    Config::from_get(|key| map.get(key).cloned()).map_err(|error| error.to_string())
}

#[test]
fn config_defaults_match_documented_values() {
    let config = config_from(&[]).expect("defaults are valid");
    assert_eq!(config.bind.to_string(), "127.0.0.1:8080");
    assert_eq!(config.database_url, "sqlite://portwatch.db");
    assert_eq!(config.watch_dir, None);
    assert_eq!(config.poll_seconds, 10);
    assert_eq!(config.max_upload_mb, 256);
    assert_eq!(config.max_upload_bytes(), 256 * 1024 * 1024);
    assert_eq!(config.web_dir, None);
    assert_eq!(config.backup_dir, PathBuf::from("./backups"));
    assert!(!config.allow_non_loopback);
}

#[test]
fn non_loopback_bind_is_refused_unless_explicitly_allowed() {
    let refused = config_from(&[("BIND", "0.0.0.0:8080")]).unwrap_err();
    assert!(refused.contains("ALLOW_NON_LOOPBACK"), "{refused}");
    let refused_v6 = config_from(&[("BIND", "[::]:8080")]).unwrap_err();
    assert!(refused_v6.contains("ALLOW_NON_LOOPBACK"), "{refused_v6}");

    let allowed = config_from(&[("BIND", "0.0.0.0:9090"), ("ALLOW_NON_LOOPBACK", "1")])
        .expect("explicit opt-in accepts non-loopback");
    assert_eq!(allowed.bind.to_string(), "0.0.0.0:9090");
    assert!(allowed.allow_non_loopback);

    let loopback_v6 = config_from(&[("BIND", "[::1]:9000")]).expect("loopback IPv6 allowed");
    assert_eq!(loopback_v6.bind.to_string(), "[::1]:9000");
}

#[test]
fn invalid_numeric_and_bind_values_are_rejected() {
    assert!(config_from(&[("BIND", "not-an-address")]).is_err());
    assert!(config_from(&[("POLL_SECONDS", "0")]).is_err());
    assert!(config_from(&[("POLL_SECONDS", "abc")]).is_err());
    assert!(config_from(&[("MAX_UPLOAD_MB", "0")]).is_err());
    assert!(config_from(&[("MAX_UPLOAD_MB", "-1")]).is_err());
    let custom = config_from(&[
        ("BIND", "127.0.0.1:18080"),
        ("DATABASE_URL", "sqlite://other.db"),
        ("WATCH_DIR", "/tmp/watch-me"),
        ("POLL_SECONDS", "3"),
        ("MAX_UPLOAD_MB", "12"),
        ("WEB_DIR", "../custom-web"),
        ("BACKUP_DIR", "/tmp/custom-backups"),
    ])
    .unwrap();
    assert_eq!(custom.bind.to_string(), "127.0.0.1:18080");
    assert_eq!(custom.database_url, "sqlite://other.db");
    assert_eq!(custom.watch_dir, Some(PathBuf::from("/tmp/watch-me")));
    assert_eq!(custom.poll_seconds, 3);
    assert_eq!(custom.max_upload_mb, 12);
    assert_eq!(custom.web_dir, Some(PathBuf::from("../custom-web")));
    assert_eq!(custom.backup_dir, PathBuf::from("/tmp/custom-backups"));
}

#[test]
fn env_example_lists_all_configuration_variables() {
    let example = include_str!("../.env.example");
    for key in [
        "BIND=",
        "DATABASE_URL=",
        "WATCH_DIR",
        "POLL_SECONDS=",
        "MAX_UPLOAD_MB=",
        "WEB_DIR=",
        "BACKUP_DIR=",
        "ALLOW_NON_LOOPBACK=",
    ] {
        assert!(example.contains(key), ".env.example missing {key}");
    }
}
