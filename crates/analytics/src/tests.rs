use std::fs;

use preferences::{Preferences, UpdateTrack};
use serde_json::{Value, json};

use crate::{
    Event, GitAction, RequestProtocol,
    client::{installation_id, prepare_event, usage_event},
};

#[test]
fn usage_data_is_shared_until_turned_off() {
    assert!(Preferences::default().share_usage_data);
    assert!(
        serde_json::from_str::<Preferences>(r#"{"vim_mode": true}"#)
            .unwrap()
            .share_usage_data
    );
    assert!(
        !serde_json::from_str::<Preferences>(r#"{"share_usage_data": false}"#)
            .unwrap()
            .share_usage_data
    );
}

#[test]
fn an_installation_keeps_its_id() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("missing/analytics-id");

    let id = installation_id(&path).unwrap();

    assert_eq!(fs::read_to_string(&path).unwrap(), id);
    assert_eq!(installation_id(&path).unwrap(), id);
}

#[test]
fn an_unreadable_id_is_replaced() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("analytics-id");
    fs::write(&path, "not an id").unwrap();

    let id = installation_id(&path).unwrap();

    assert_ne!(id, "not an id");
    assert_eq!(fs::read_to_string(&path).unwrap(), id);
}

#[test]
fn events_carry_the_app_and_stay_anonymous() {
    let raw = usage_event(
        "installation",
        Event::RequestSent {
            protocol: RequestProtocol::Http,
            saved: true,
        },
    );
    assert!(prepare_event(raw.clone(), "1.2.3", false).is_none());

    let event = prepare_event(raw, "1.2.3", true).unwrap();
    assert_eq!(event.event_name(), "request_sent");
    assert_eq!(event.distinct_id(), "installation");
    assert_eq!(
        event.options().get("process_person_profile"),
        Some(&json!(false))
    );

    let properties = event.properties();
    assert_eq!(properties.get("protocol"), Some(&json!("http")));
    assert_eq!(properties.get("saved"), Some(&json!(true)));
    assert_eq!(properties.get("$lib"), Some(&json!("request-eagle")));
    assert_eq!(properties.get("$app_version"), Some(&json!("1.2.3")));
    assert_eq!(properties.get("arch"), Some(&json!(std::env::consts::ARCH)));
    assert!(properties.get("$os").is_some_and(Value::is_string));
    assert!(!properties.contains_key("$lib_version"));
}

#[test]
fn every_event_variant_serializes_with_expected_schema() {
    let cases = [
        (
            Event::AppOpened {
                update_track: UpdateTrack::Stable,
            },
            "app_opened",
            json!({ "update_track": "stable" }),
        ),
        (
            Event::RequestSent {
                protocol: RequestProtocol::Grpc,
                saved: false,
            },
            "request_sent",
            json!({ "protocol": "grpc", "saved": false }),
        ),
        (
            Event::RequestSent {
                protocol: RequestProtocol::WebSocket,
                saved: true,
            },
            "request_sent",
            json!({ "protocol": "websocket", "saved": true }),
        ),
        (
            Event::CollectionRunStarted { requests: 4 },
            "collection_run_started",
            json!({ "requests": 4 }),
        ),
        (
            Event::FlowRunStarted { blocks: 7 },
            "flow_run_started",
            json!({ "blocks": 7 }),
        ),
        (
            Event::ImportFinished {
                collections: 1,
                environments: 2,
                skipped_requests: 3,
                failed: 0,
            },
            "import_finished",
            json!({
                "collections": 1,
                "environments": 2,
                "skipped_requests": 3,
                "failed": 0,
            }),
        ),
        (Event::CurlImported, "curl_imported", json!({})),
        (
            Event::CollectionFolderOpened,
            "collection_folder_opened",
            json!({}),
        ),
        (
            Event::GitActionFinished {
                action: GitAction::Sync,
                succeeded: true,
            },
            "git_action_finished",
            json!({ "action": "sync", "succeeded": true }),
        ),
        (
            Event::AgentThreadStarted { agent: "claude" },
            "agent_thread_started",
            json!({ "agent": "claude" }),
        ),
        (
            Event::AgentMessageSent {
                agent: "codex",
                cites: 1,
                sources: vec!["Response body"],
                mentions: 2,
            },
            "agent_message_sent",
            json!({
                "agent": "codex",
                "cites": 1,
                "sources": ["Response body"],
                "mentions": 2,
            }),
        ),
    ];

    for (event, expected_name, expected_fields) in cases {
        let prepared = prepare_event(usage_event("installation", event), "1.2.3", true).unwrap();
        assert_eq!(prepared.event_name(), expected_name);
        assert_eq!(
            prepared.options().get("process_person_profile"),
            Some(&json!(false))
        );
        for (key, value) in expected_fields.as_object().unwrap() {
            assert_eq!(
                prepared.properties().get(key),
                Some(value),
                "{expected_name}.{key}"
            );
        }
    }
}

#[test]
fn exceptions_scrub_messages_and_local_paths_while_keeping_symbolication_data() {
    let mut raw = posthog::Event::new_anon("$exception");
    raw.insert_prop(
        "$exception_panic_file",
        "/Users/alice/work/request-eagle/crates/workspace/src/main_view.rs",
    )
    .unwrap();
    raw.insert_prop("$exception_panic_line", 42u32).unwrap();
    raw.insert_prop(
        "$debug_images",
        json!([{
            "type": "macho",
            "debug_id": "5CA8CD9F-D2A6-3004-9915-44CC46CFA9D4",
            "image_addr": "0x100000000",
            "code_file": "/Users/alice/Applications/Request Eagle.app/Contents/MacOS/request-eagle",
            "arch": "arm64",
        }]),
    )
    .unwrap();
    raw.insert_prop(
        "$exception_list",
        json!([
            {
                "type": "panic",
                "value": "failed calling https://secret.example/token=abc",
                "mechanism": { "type": "panic", "handled": false, "synthetic": false },
                "stacktrace": {
                    "type": "raw",
                    "frames": [{
                        "filename": "/Users/alice/work/request-eagle/crates/workspace/src/main_view.rs",
                        "lineno": 42,
                        "function": "workspace::main_view::send",
                        "instruction_addr": "0x100004200",
                        "image_addr": "0x100000000",
                    }]
                }
            },
            {
                "type": "io::Error",
                "value": "permission denied: /Users/alice/.request-eagle/collections/private.toml",
                "mechanism": { "type": "generic", "handled": true, "synthetic": false },
            }
        ]),
    )
    .unwrap();

    assert!(prepare_event(raw.clone(), "0.1.57", false).is_none());

    let prepared = prepare_event(raw, "0.1.57", true).unwrap();
    let props = prepared.properties();
    assert_eq!(
        props.get("$exception_panic_file"),
        Some(&json!("crates/workspace/src/main_view.rs"))
    );
    assert_eq!(
        props["$debug_images"][0]["code_file"],
        json!("request-eagle")
    );
    assert_eq!(
        props["$debug_images"][0]["debug_id"],
        json!("5CA8CD9F-D2A6-3004-9915-44CC46CFA9D4")
    );
    assert_eq!(
        props["$exception_list"][0]["value"],
        json!("panic at crates/workspace/src/main_view.rs:42")
    );
    assert_eq!(
        props["$exception_list"][0]["stacktrace"]["frames"][0]["filename"],
        json!("crates/workspace/src/main_view.rs")
    );
    assert_eq!(
        props["$exception_list"][0]["stacktrace"]["frames"][0]["instruction_addr"],
        json!("0x100004200")
    );
    assert_eq!(props["$exception_list"][1]["value"], json!("io::Error"));
    assert_eq!(props.get("$lib"), Some(&json!("request-eagle")));
    assert_eq!(props.get("$app_version"), Some(&json!("0.1.57")));
    assert_eq!(
        prepared.options().get("process_person_profile"),
        Some(&json!(false))
    );
}
