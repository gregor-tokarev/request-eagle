use std::fs;

use tempfile::tempdir;

use crate::{Preferences, PreferencesFile, ProxyMode, ProxyPreferences};

#[test]
fn proxy_credentials_are_never_serialized_to_json() {
    let mut preferences = Preferences::default();
    preferences.request.proxy = ProxyPreferences {
        mode: ProxyMode::Custom,
        host: "proxy.example.com".into(),
        port: 8443,
        authentication: true,
        username: "alice".into(),
        password: "super-secret-password".into(),
        ..ProxyPreferences::default()
    };

    let json = serde_json::to_string_pretty(&preferences).unwrap();

    assert!(!json.contains("alice"), "username leaked into JSON: {json}");
    assert!(
        !json.contains("super-secret-password"),
        "password leaked into JSON: {json}"
    );
    assert!(
        !json.contains("\"username\""),
        "username key in JSON: {json}"
    );
    assert!(
        !json.contains("\"password\""),
        "password key in JSON: {json}"
    );
}

#[test]
fn invalid_proxy_credentials_id_is_rejected() {
    let directory = tempdir().unwrap();
    fs::write(
        directory.path().join("preferences.json"),
        r#"{"proxy_credentials_id": "not-a-uuid"}"#,
    )
    .unwrap();

    let error = PreferencesFile::new(directory.path()).read().unwrap_err();
    assert!(
        format!("{error:#}").contains("Invalid proxy credential reference"),
        "unexpected error: {error:#}"
    );
}

#[test]
fn ordinary_updates_are_blocked_until_legacy_proxy_credentials_migrate() {
    let directory = tempdir().unwrap();
    let original = r#"{
  "vim_mode": false,
  "request": {
    "proxy": {
      "mode": "custom",
      "host": "proxy.example.com",
      "port": 8080,
      "authentication": true,
      "username": "legacy-user",
      "password": "legacy-password"
    }
  }
}"#;
    let path = directory.path().join("preferences.json");
    fs::write(&path, original).unwrap();

    let file = PreferencesFile::new(directory.path());
    // Public reads never return legacy plaintext secrets.
    let loaded = file.read().unwrap();
    assert!(loaded.request.proxy.username.is_empty());
    assert!(loaded.request.proxy.password.is_empty());

    let error = file
        .update(|prefs| {
            prefs.vim_mode = true;
            Ok(())
        })
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("Migrate legacy proxy credentials"),
        "unexpected error: {error:#}"
    );

    // Original file stays untouched so the only copy of the credentials is never lost.
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn ordinary_update_rejects_proxy_edits() {
    let directory = tempdir().unwrap();
    let file = PreferencesFile::new(directory.path());

    let error = file
        .update(|prefs| {
            prefs.request.proxy.mode = ProxyMode::Disabled;
            Ok(())
        })
        .unwrap_err();
    assert!(
        format!("{error:#}").contains("update_proxy"),
        "unexpected error: {error:#}"
    );
}
