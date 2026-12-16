use preferences::UpdateTrack;
use serde_json::{Value, json};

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
    pub(crate) fn into_parts(self) -> (&'static str, Value) {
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
