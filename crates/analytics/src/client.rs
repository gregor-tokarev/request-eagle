use std::{
    fmt, fs, io,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use gpui_kit::{App, Global};
use posthog::{
    CaptureExceptionOptions, ClientOptions, ClientOptionsBuilder, ErrorTrackingOptionsBuilder,
    PostHogError,
};
use preferences::Preferences;
use serde_json::Value;
use uuid::Uuid;

use crate::event::Event;

/// The PostHog project token. Release builds embed it, so builds from source
/// send nothing.
const TOKEN: Option<&str> = option_env!("REQUEST_EAGLE_POSTHOG_TOKEN");

const HOST: &str = "https://eu.i.posthog.com";

/// Optional PostHog release ID embedded at build time so exceptions link to
/// their release even before symbol lookup runs.
const RELEASE_ID: Option<&str> = option_env!("POSTHOG_RELEASE_ID");

/// Shared between the UI thread and PostHog's background worker / panic hook so
/// turning off "Share usage data" stops both usage events and crash reports.
static SHARING_ENABLED: AtomicBool = AtomicBool::new(false);

struct Analytics {
    /// A random ID that tells this installation's events apart. Nothing
    /// links it to the person using it.
    distinct_id: String,
}

impl Global for Analytics {}

/// Start sending usage events and panic reports from a release build.
/// `directory` keeps the installation ID.
pub fn init(directory: &Path, app_version: &'static str, cx: &mut App) {
    let Some(token) = TOKEN.filter(|token| !token.trim().is_empty()) else {
        return;
    };

    let distinct_id = match installation_id(&directory.join("analytics-id")) {
        Ok(distinct_id) => distinct_id,
        Err(error) => {
            eprintln!("Usage data is not sent: {error}");
            return;
        }
    };

    sync_sharing_enabled(cx);
    cx.observe_global::<Preferences>(|cx| sync_sharing_enabled(cx))
        .detach();

    install_tls_provider();
    let options = client_options(token, HOST, app_version, true, || {
        SHARING_ENABLED.load(Ordering::Acquire)
    });
    if let Err(error) = posthog::init_global(options)
        && !matches!(error, posthog::Error::AlreadyInitialized)
    {
        eprintln!("Usage data is not sent: {error}");
        return;
    }

    // Complete the bounded flush synchronously before GPUI starts its 200 ms
    // quit-future timeout, so macOS termination does not drop queued events.
    cx.on_app_quit(|_| {
        shutdown();
        async {}
    })
    .detach();

    cx.set_global(Analytics { distinct_id });
}

/// Flush queued events and stop PostHog's background worker before process exit.
pub fn shutdown() {
    posthog::shutdown();
}

/// Send an anonymous usage event. Nothing is sent while usage data is turned
/// off in Settings, or when preferences could not be read, since they may turn
/// it off.
pub fn capture(event: Event, cx: &App) {
    let Some(analytics) = cx.try_global::<Analytics>() else {
        return;
    };

    if !sharing_allowed(cx) {
        return;
    }

    posthog::capture(usage_event(&analytics.distinct_id, event));
}

/// Capture a handled error for PostHog Error Tracking. Nothing is sent while
/// usage data is turned off in Settings, or when preferences could not be read.
pub fn capture_exception<E>(error: &E, cx: &App)
where
    E: std::error::Error + ?Sized,
{
    let Some(analytics) = cx.try_global::<Analytics>() else {
        return;
    };

    if !sharing_allowed(cx) {
        return;
    }

    let options = CaptureExceptionOptions::new()
        .distinct_id(analytics.distinct_id.clone())
        .option("process_person_profile", false)
        .expect("bool serializes to JSON");
    if let Err(error) = posthog::capture_exception_with(error, options) {
        log::warn!("Could not capture error for PostHog: {error}");
    }
}

/// Capture a categorized handled failure without leaking raw user error text.
/// `kind` should be a stable snake_case identifier (e.g. `update_check_failed`),
/// and `properties` must contain only non-sensitive categorical metadata.
pub fn capture_error(kind: &'static str, properties: &[(&str, Value)], cx: &App) {
    let Some(analytics) = cx.try_global::<Analytics>() else {
        return;
    };

    if !sharing_allowed(cx) {
        return;
    }

    let mut options = CaptureExceptionOptions::new()
        .distinct_id(analytics.distinct_id.clone())
        .fingerprint(format!("request-eagle:{kind}"))
        .option("process_person_profile", false)
        .expect("bool serializes to JSON");
    if let Ok(updated) = options.clone().property("$issue_name", kind) {
        options = updated;
    }
    if let Ok(updated) = options.clone().property("error_kind", kind) {
        options = updated;
    }
    for (key, value) in properties {
        if let Ok(updated) = options.clone().property(*key, value) {
            options = updated;
        }
    }

    if let Err(error) = posthog::capture_exception_with(&TrackedError(kind), options) {
        log::warn!("Could not capture error for PostHog: {error}");
    }
}

#[derive(Debug)]
struct TrackedError(&'static str);

impl fmt::Display for TrackedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for TrackedError {}

fn sharing_allowed(cx: &App) -> bool {
    preferences::load_error(cx).is_none()
        && cx
            .try_global::<Preferences>()
            .is_some_and(|preferences| preferences.share_usage_data)
}

fn sync_sharing_enabled(cx: &App) {
    SHARING_ENABLED.store(sharing_allowed(cx), Ordering::Release);
}

fn install_tls_provider() {
    // Both `ring` and `aws-lc-rs` exist in the workspace dependency graph, so
    // rustls requires an explicit process-level CryptoProvider before reqwest
    // constructs its TLS client.
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn client_options(
    token: &str,
    host: &str,
    app_version: &'static str,
    capture_panics: bool,
    mut is_enabled: impl FnMut() -> bool + Send + 'static,
) -> ClientOptions {
    let error_tracking = ErrorTrackingOptionsBuilder::default()
        .capture_panics(capture_panics)
        .in_app_exclude_paths(vec![
            "analytics::client::capture_error".to_string(),
            "analytics::client::capture_exception".to_string(),
            "crates/analytics/src/client.rs".to_string(),
        ])
        .build()
        .expect("default error tracking options are valid");

    ClientOptionsBuilder::default()
        .api_key(token.to_string())
        .host(host)
        .is_server(false)
        // One attempt avoids retrying already-preprocessed batches after the
        // user turns off "Share usage data" and keeps offline quits bounded.
        .max_capture_attempts(1)
        .request_timeout_seconds(3)
        .shutdown_timeout_ms(1500)
        .error_tracking(error_tracking)
        .before_send(move |event| prepare_event(event, app_version, is_enabled()))
        .on_error(|failure| {
            // Being offline is expected. A rejected event points at the build.
            if let PostHogError::Capture(capture) = failure
                && let Some(status) = capture.status()
            {
                log::warn!("PostHog rejected an event: {status}");
            }
        })
        .build()
        .expect("PostHog client options are valid")
}

/// The ID kept in `path`, or a new one saved there.
pub(crate) fn installation_id(path: &Path) -> io::Result<String> {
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

/// Build a PostHog SDK event for a typed usage event.
pub(crate) fn usage_event(distinct_id: &str, event: Event) -> posthog::Event {
    let (event_name, properties) = event.into_parts();
    let mut sdk_event = posthog::Event::new(event_name, distinct_id);
    if let Value::Object(properties) = properties {
        for (key, value) in properties {
            let _ = sdk_event.insert_prop(key, value);
        }
    }
    let _ = sdk_event.insert_option("process_person_profile", false);
    sdk_event
}

/// Enforce privacy opt-out, scrub user-identifying values from exceptions, and
/// stamp Request Eagle metadata onto every outgoing event before serialization.
pub(crate) fn prepare_event(
    mut event: posthog::Event,
    app_version: &'static str,
    enabled: bool,
) -> Option<posthog::Event> {
    if !enabled {
        return None;
    }

    if event.event_name() == "$exception" {
        sanitize_exception(&mut event);
    }

    let _ = event.insert_prop("$lib", "request-eagle");
    event.remove_prop("$lib_version");
    event.remove_prop("$lib_version__major");
    event.remove_prop("$lib_version__minor");
    event.remove_prop("$lib_version__patch");
    let _ = event.insert_prop("$app_version", app_version);
    if let Some(release_id) = RELEASE_ID.map(str::trim).filter(|id| !id.is_empty()) {
        let _ = event.insert_prop("$release_id", release_id);
    }
    let _ = event.insert_prop("$os", os());
    let _ = event.insert_prop("arch", std::env::consts::ARCH);
    // Events stay anonymous, without a person profile.
    event.remove_prop("$process_person_profile");
    let _ = event.insert_option("process_person_profile", false);
    Some(event)
}

/// Strip raw panic/error messages and local directory paths from `$exception`
/// payloads so request contents, collection names, or OS usernames cannot leak,
/// while preserving stack frames, line locations, and debug IDs for symbolication.
fn sanitize_exception(event: &mut posthog::Event) {
    let panic_file = event
        .remove_prop("$exception_panic_file")
        .map(|value| value.as_str().map(sanitize_source_path).unwrap_or_default());
    if let Some(ref file) = panic_file {
        let _ = event.insert_prop("$exception_panic_file", file);
    }
    let panic_line = event
        .properties()
        .get("$exception_panic_line")
        .and_then(Value::as_u64);

    if let Some(mut images) = event.remove_prop("$debug_images") {
        if let Some(list) = images.as_array_mut() {
            for image in list {
                if let Some(obj) = image.as_object_mut()
                    && let Some(file) = obj.get("code_file").and_then(Value::as_str)
                {
                    obj.insert("code_file".into(), Value::String(basename(file).into()));
                }
            }
        }
        let _ = event.insert_prop("$debug_images", images);
    }

    let error_kind = event
        .properties()
        .get("error_kind")
        .and_then(Value::as_str)
        .filter(|kind| !kind.is_empty())
        .map(str::to_owned);

    if let Some(mut exceptions) = event.remove_prop("$exception_list") {
        if let Some(list) = exceptions.as_array_mut() {
            for item in list {
                let Some(obj) = item.as_object_mut() else {
                    continue;
                };

                let is_panic = obj
                    .get("mechanism")
                    .and_then(|m| m.get("type"))
                    .and_then(Value::as_str)
                    == Some("panic");
                let safe_value = if is_panic {
                    match (&panic_file, panic_line) {
                        (Some(file), Some(line)) if !file.is_empty() => {
                            format!("panic at {file}:{line}")
                        }
                        _ => "panic".into(),
                    }
                } else if let Some(ref kind) = error_kind {
                    obj.insert("type".into(), Value::String(kind.clone()));
                    kind.clone()
                } else {
                    obj.get("type")
                        .and_then(Value::as_str)
                        .filter(|name| !name.is_empty())
                        .unwrap_or("error")
                        .to_string()
                };
                obj.insert("value".into(), Value::String(safe_value));

                if let Some(frames) = obj
                    .get_mut("stacktrace")
                    .and_then(|st| st.get_mut("frames"))
                    .and_then(Value::as_array_mut)
                {
                    for frame in frames {
                        if let Some(frame_obj) = frame.as_object_mut()
                            && let Some(filename) =
                                frame_obj.get("filename").and_then(Value::as_str)
                        {
                            let clean = sanitize_source_path(filename);
                            frame_obj.insert("filename".into(), Value::String(clean));
                        }
                    }
                }
            }
        }
        let _ = event.insert_prop("$exception_list", exceptions);
    }
}

/// Keep relative workspace/stdlib source paths, stripping local machine prefixes.
fn sanitize_source_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let is_absolute = normalized.starts_with('/')
        || (normalized.len() >= 2
            && normalized.as_bytes()[0].is_ascii_alphabetic()
            && normalized.as_bytes()[1] == b':');
    if !is_absolute {
        return normalized;
    }

    for marker in ["/crates/", "/library/"] {
        if let Some(index) = normalized.rfind(marker) {
            return normalized[index + 1..].to_string();
        }
    }

    basename(&normalized).to_string()
}

fn basename(path: &str) -> &str {
    path.rsplit(['/', '\\'])
        .find(|segment| !segment.is_empty())
        .unwrap_or("")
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
