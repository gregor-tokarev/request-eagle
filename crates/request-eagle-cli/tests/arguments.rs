use serde_json::Value;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn help_and_version_use_stdout_and_exit_successfully() {
    for args in [
        vec![],
        vec!["--help"],
        vec!["-h"],
        vec!["help"],
        vec!["call", "--help"],
        vec!["help", "call"],
        vec!["schema", "--help"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_request-eagle-cli"))
            .args(&args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        assert!(output.stderr.is_empty());
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains("Usage: request-eagle-cli"), "{help}");
        assert!(help.contains("--data-dir") && help.contains("--collections-dir"));
        if args.contains(&"call") {
            assert!(help.contains("<JSON>") && help.contains("stdin"));
        }
    }

    for flag in ["--version", "-V"] {
        let output = Command::new(env!("CARGO_BIN_EXE_request-eagle-cli"))
            .arg(flag)
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let version = String::from_utf8(output.stdout).unwrap();
        assert!(version.starts_with("request-eagle-cli "));
        assert!(version.ends_with(" (format 1)\n"), "{version}");
    }
}

#[test]
fn help_and_schema_are_self_describing() {
    let help = Command::new(env!("CARGO_BIN_EXE_request-eagle-cli"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(help.status.success());
    let help = String::from_utf8(help.stdout).unwrap();
    for needle in [
        "call -",
        "secrets",
        "trust_scripts",
        "collections.get",
        "flows.blocks",
        "fql.evaluate",
        "HTTP/gRPC error statuses",
    ] {
        assert!(
            help.contains(needle),
            "missing {needle:?} in --help:\n{help}"
        );
    }

    let schema = Command::new(env!("CARGO_BIN_EXE_request-eagle-cli"))
        .arg("schema")
        .output()
        .unwrap();
    assert!(schema.status.success());
    let schema = String::from_utf8(schema.stdout).unwrap();
    assert!(schema.contains("collections.get"));
    assert!(schema.contains("requests.get"));
    assert!(schema.contains("flows.blocks"));
}

#[test]
fn every_cli_command_schema_is_documented_and_closed() {
    let output = Command::new(env!("CARGO_BIN_EXE_request-eagle-cli"))
        .arg("schema")
        .output()
        .unwrap();
    assert!(output.status.success());
    let payload: Value = serde_json::from_slice(&output.stdout).unwrap();
    let commands = payload["result"]["commands"]["oneOf"]
        .as_array()
        .expect("schema result.commands.oneOf should be an array");
    assert!(
        !commands.is_empty(),
        "schema should list at least one command"
    );

    for entry in commands {
        let name = entry["properties"]["command"]["const"]
            .as_str()
            .unwrap_or_else(|| panic!("command variant missing properties.command.const: {entry}"));
        assert!(!name.is_empty(), "command name must be non-empty: {entry}");
        let description = entry["description"].as_str().unwrap_or("");
        assert!(
            !description.trim().is_empty(),
            "CLI command `{name}` must have a non-empty doc description in schema"
        );
        assert_eq!(
            entry["additionalProperties"],
            Value::Bool(false),
            "CLI command `{name}` must reject unknown fields (`#[serde(deny_unknown_fields)]`)"
        );
    }
}

#[test]
fn invalid_arguments_return_json_without_touching_storage() {
    let directory = tempdir().unwrap();
    let data = directory.path().join("untouched");
    let create = r#"{"command":"collections.create"}"#;

    for args in [
        vec![],
        vec!["--unknown"],
        vec!["--collections-dir"],
        vec!["unknown"],
        vec!["schema", "extra"],
        vec!["call"],
        vec!["call", create, "extra"],
        vec!["call", create, "--unknown"],
        vec!["call", create, "--collections-dir"],
        vec!["call", "{"],
        vec!["call", "{}"],
        vec!["--data-dir", "duplicate", "call", create],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_request-eagle-cli"))
            .arg("--data-dir")
            .arg(&data)
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(output.stderr.is_empty());
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["version"], 1);
        assert_eq!(result["ok"], false);
        assert_eq!(result["error"]["code"], "invalid_input");
        assert!(!result["error"]["message"].as_str().unwrap().is_empty());
        assert!(!data.exists(), "{args:?} changed storage");
    }
}

#[test]
fn directory_options_work_before_and_after_the_subcommand() {
    for placement in 0..3 {
        let directory = tempdir().unwrap();
        let data = directory.path().join("data with spaces");
        let collections = directory.path().join("selected collections");
        let ignored = directory.path().join("ignored");
        let options = [
            format!("--data-dir={}", data.display()),
            format!("--collections-dir={}", collections.display()),
        ];
        let mut args = vec![
            "call".to_owned(),
            r#"{"command":"collections.create"}"#.to_owned(),
        ];
        args.splice(placement..placement, options);

        let output = Command::new(env!("CARGO_BIN_EXE_request-eagle-cli"))
            .args(&args)
            .env("REQUEST_EAGLE_COLLECTIONS_DIR", &ignored)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        assert!(output.stderr.is_empty());
        let result: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["ok"], true);
        assert_eq!(
            result["result"]["path"],
            collections.join("New Collection").to_str().unwrap()
        );
        assert!(collections.join("New Collection").is_dir());
        assert!(!ignored.exists());
        assert!(!data.join("collections").exists());
    }
}
