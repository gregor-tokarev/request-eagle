//! Anonymous usage data, sent to PostHog to learn which features people use.

use std::{fs, io, path::Path};

use gpui_kit::{App, Global};
use preferences::{Preferences, UpdateTrack};
use serde_json::{Value, json};
use uuid::Uuid;

/// The PostHog project token. Release builds embed it, so builds from source
/// send nothing.
const TOKEN: Option<&str> = option_env!("REQUEST_EAGLE_POSTHOG_TOKEN");

const ENDPOINT: &str = "https://eu.i.posthog.com/i/v0/e/";

/// Request protocol counted in [`Event::RequestSent`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequestProtocol {
    Http,
    Grpc,
    WebSocket,
}

impl RequestProtocol {
    fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Grpc => "grpc",
            Self::WebSocket => "websocket",
        }
    }
}

/// Git action counted in [`Event::GitActionFinished`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitAction {
    Init,
    Commit,
    Pull,
    Push,
    Sync,
    Publish,
}

impl GitAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Init => "init",
            Self::Commit => "commit",
            Self::Pull => "pull",
            Self::Push => "push",
            Self::Sync => "sync",
            Self::Publish => "publish",
        }
    }
}

/// Anonymous usage events. Fields are restricted to typed enums, counts,
/// booleans, and static labels so user data (URLs, headers, bodies, collection
/// or environment contents, or names) cannot enter a payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    AppOpened {
        update_track: UpdateTrack,
    },
    RequestSent {
        protocol: RequestProtocol,
        saved: bool,
    },
    CollectionRunStarted {
        requests: usize,
    },
    FlowRunStarted {
        blocks: usize,
    },
    ImportFinished {
        collections: usize,
        environments: usize,
        skipped_requests: usize,
        failed: usize,
    },
    CurlImported,
    CollectionFolderOpened,
    GitActionFinished {
        action: GitAction,
        succeeded: bool,
    },
    AgentThreadStarted {
        agent: &'static str,
    },
    AgentMessageSent {
        agent: &'static str,
        cites: usize,
        sources: Vec<&'static str>,
        mentions: usize,
    },
}

impl Event {
    fn into_parts(self) -> (&'static str, Value) {
        match self {
            Self::AppOpened { update_track } => {
                ("app_opened", json!({ "update_track": update_track }))
            }
            Self::RequestSent { protocol, saved } => (
                "request_sent",
                json!({ "protocol": protocol.as_str(), "saved": saved }),
            ),
            Self::CollectionRunStarted { requests } => {
                ("collection_run_started", json!({ "requests": requests }))
            }
            Self::FlowRunStarted { blocks } => ("flow_run_started", json!({ "blocks": blocks })),
            Self::ImportFinished {
                collections,
                environments,
                skipped_requests,
                failed,
            } => (
                "import_finished",
                json!({
                    "collections": collections,
                    "environments": environments,
                    "skipped_requests": skipped_requests,
                    "failed": failed,
                }),
            ),
            Self::CurlImported => ("curl_imported", json!({})),
            Self::CollectionFolderOpened => ("collection_folder_opened", json!({})),
            Self::GitActionFinished { action, succeeded } => (
                "git_action_finished",
                json!({ "action": action.as_str(), "succeeded": succeeded }),
            ),
            Self::AgentThreadStarted { agent } => {
                ("agent_thread_started", json!({ "agent": agent }))
            }
            Self::AgentMessageSent {
                agent,
                cites,
                sources,
                mentions,
            } => (
                "agent_message_sent",
                json!({
                    "agent": agent,
                    "cites": cites,
                    "sources": sources,
                    "mentions": mentions,
                }),
            ),
        }
    }
}

struct Analytics {
    token: &'static str,
    /// A random ID that tells this installation's events apart. Nothing
    /// links it to the person using it.
    distinct_id: String,
    app_version: &'static str,
}

impl Global for Analytics {}

/// Send events from a release build. `directory` keeps the installation ID.
pub fn init(directory: &Path, app_version: &'static str, cx: &mut App) {
    let Some(token) = TOKEN else {
        return;
    };

    match installation_id(&directory.join("analytics-id")) {
        Ok(distinct_id) => cx.set_global(Analytics {
            token,
            distinct_id,
            app_version,
        }),
        Err(error) => eprintln!("Usage data is not sent: {error}"),
    }
}

/// Send an anonymous usage event. Nothing is sent while usage data is turned
/// off in Settings, or when the preferences could not be read, since they may
/// turn it off.
pub fn capture(event: Event, cx: &App) {
    let Some(analytics) = cx.try_global::<Analytics>() else {
        return;
    };

    let allowed = preferences::load_error(cx).is_none()
        && cx
            .try_global::<Preferences>()
            .is_some_and(|preferences| preferences.share_usage_data);
    if !allowed {
        return;
    }

    let body = payload(analytics, event).to_string();
    let response = cx.http_client().post_json(ENDPOINT, body.into());

    cx.background_executor()
        .spawn(async move {
            // Being offline is expected. A rejected event points at the build.
            if let Ok(response) = response.await
                && !response.status().is_success()
            {
                log::warn!("PostHog rejected a usage event: {}", response.status());
            }
        })
        .detach();
}

/// The ID kept in `path`, or a new one saved there.
fn installation_id(path: &Path) -> io::Result<String> {
    if let Ok(saved) = fs::read_to_string(path)
        && let Ok(id) = Uuid::parse_str(saved.trim())
    {
        return Ok(id.to_string());
    }

    let id = Uuid::new_v4().to_string();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, &id)?;

    Ok(id)
}

/// The event as PostHog's capture endpoint takes it.
fn payload(analytics: &Analytics, event: Event) -> Value {
    let (event_name, mut properties) = event.into_parts();
    if let Value::Object(properties) = &mut properties {
        properties.extend([
            ("$lib".into(), "request-eagle".into()),
            ("$app_version".into(), analytics.app_version.into()),
            ("$os".into(), os().into()),
            ("arch".into(), std::env::consts::ARCH.into()),
            // Events stay anonymous, without a person profile.
            ("$process_person_profile".into(), false.into()),
        ]);
    }

    json!({
        "api_key": analytics.token,
        "event": event_name,
        "distinct_id": analytics.distinct_id,
        "properties": properties,
    })
}

/// The operating system as PostHog names it.
fn os() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use preferences::{Preferences, UpdateTrack};
    use serde_json::json;

    use super::{Analytics, Event, GitAction, RequestProtocol, installation_id, payload};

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
        let analytics = Analytics {
            token: "phc_test",
            distinct_id: "installation".into(),
            app_version: "1.2.3",
        };

        let event = payload(
            &analytics,
            Event::RequestSent {
                protocol: RequestProtocol::Http,
                saved: true,
            },
        );

        assert_eq!(event["api_key"], "phc_test");
        assert_eq!(event["event"], "request_sent");
        assert_eq!(event["distinct_id"], "installation");

        let properties = &event["properties"];
        assert_eq!(properties["protocol"], "http");
        assert_eq!(properties["saved"], true);
        assert_eq!(properties["$lib"], "request-eagle");
        assert_eq!(properties["$app_version"], "1.2.3");
        assert_eq!(properties["arch"], std::env::consts::ARCH);
        assert_eq!(properties["$process_person_profile"], false);
        assert!(properties["$os"].is_string());
    }

    #[test]
    fn every_event_variant_serializes_with_expected_schema() {
        let analytics = Analytics {
            token: "phc_test",
            distinct_id: "installation".into(),
            app_version: "1.2.3",
        };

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
            let body = payload(&analytics, event);
            assert_eq!(body["event"], expected_name);
            assert_eq!(body["properties"]["$process_person_profile"], false);
            for (key, value) in expected_fields.as_object().unwrap() {
                assert_eq!(&body["properties"][key], value, "{expected_name}.{key}");
            }
        }
    }
}
