use gpui_kit::{App, Entity, actions};

use crate::logs;

actions!(
    request_eagle,
    [
        CheckForUpdates,
        Quit,
        ShowLogs,
        OpenGuides,
        ReportIssue,
        Minimize,
        Zoom,
        ToggleFullScreen
    ]
);

#[cfg(target_os = "macos")]
actions!(request_eagle, [Hide, HideOthers, ShowAll]);

const SHOW_LOGS_DESCRIPTION: &str = if cfg!(target_os = "macos") {
    "Reveal the log file in Finder."
} else if cfg!(windows) {
    "Reveal the log file in Explorer."
} else {
    "Reveal the log file in the file manager."
};

pub fn init(updater: Entity<updater::Updater>, cx: &mut App) {
    macro_rules! register {
        ($action:expr, $label:expr, $desc:expr, $keys:expr) => {
            keybindings_service::register($action, $label, $desc, "Application", $keys, None, cx)
                .expect("default application keybinding should be valid")
        };
    }

    register!(
        CheckForUpdates,
        "Check for updates",
        "Look for a newer version of Request Eagle.",
        None
    );
    register!(ShowLogs, "Show logs", SHOW_LOGS_DESCRIPTION, None);
    register!(
        Quit,
        "Quit Request Eagle",
        "Close every window and quit the application.",
        Some("secondary-q")
    );

    register!(
        Minimize,
        "Minimize",
        "Minimize the window.",
        cfg!(target_os = "macos").then_some("cmd-m")
    );
    register!(
        ToggleFullScreen,
        "Toggle full screen",
        "Enter or leave full screen.",
        Some(if cfg!(target_os = "macos") {
            "ctrl-cmd-f"
        } else {
            "f11"
        })
    );

    #[cfg(target_os = "macos")]
    {
        register!(
            Hide,
            "Hide Request Eagle",
            "Hide the application.",
            Some("cmd-h")
        );
        register!(
            HideOthers,
            "Hide others",
            "Hide other applications.",
            Some("cmd-alt-h")
        );
        cx.on_action(|_: &Hide, cx| cx.hide())
            .on_action(|_: &HideOthers, cx| cx.hide_other_apps())
            .on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    }

    cx.on_action(move |_: &CheckForUpdates, cx| {
        updater.update(cx, |updater, cx| updater.check(cx));
        cx.defer(|cx| cx.dispatch_action(&workspace::OpenGeneralSettings));
    })
    .on_action(|_: &OpenGuides, cx| {
        cx.open_url("https://github.com/gregor-tokarev/request-eagle#guides")
    })
    .on_action(|_: &ReportIssue, cx| {
        cx.open_url("https://github.com/gregor-tokarev/request-eagle/issues/new")
    })
    .on_action(|_: &ShowLogs, cx| {
        if let Some(path) = logs::file() {
            cx.reveal_path(&path);
        }
    })
    .on_action(|_: &Quit, cx| cx.quit());
}
