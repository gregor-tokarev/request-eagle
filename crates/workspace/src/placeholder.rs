use gpui_kit::component::{button::*, *};
use gpui_kit::*;
use request_eagle_theme::protocol_icon;
use request_eagle_theme::shortcut_keycaps;

use crate::actions::{
    ImportCollection, NewCollection, NewFlow, NewGrpcTab, NewTab, NewWebSocketTab,
    ToggleCommandPalette,
};

/// What the main view shows while no tab is open: the app's mark and ways to
/// open a tab. The commands run from `focus`, the main view's, so they reach
/// the workspace wherever focus is.
pub(crate) fn placeholder(focus: &FocusHandle, window: &Window, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let requests: [(&str, &str, Icon, &dyn Action); 4] = [
        (
            "placeholder-new-http",
            "New HTTP request",
            protocol_icon("HTTP", cx),
            &NewTab,
        ),
        (
            "placeholder-new-grpc",
            "New gRPC request",
            protocol_icon("gRPC", cx),
            &NewGrpcTab,
        ),
        (
            "placeholder-new-websocket",
            "New WebSocket request",
            protocol_icon("WS", cx),
            &NewWebSocketTab,
        ),
        (
            "placeholder-new-flow",
            "New flow",
            Icon::default()
                .path("icons/workflow.svg")
                .text_color(theme.primary),
            &NewFlow,
        ),
    ];
    let commands: [(&str, &str, Icon, &dyn Action); 3] = [
        (
            "placeholder-new-collection",
            "New collection",
            Icon::new(IconName::Folder),
            &NewCollection,
        ),
        (
            "placeholder-import",
            "Import",
            Icon::default().path("icons/import.svg"),
            &ImportCollection,
        ),
        (
            "placeholder-find",
            "Find in workspace",
            Icon::new(IconName::Search),
            &ToggleCommandPalette,
        ),
    ];

    let row = |(id, label, icon, action): (&'static str, &'static str, Icon, &dyn Action)| {
        let focus = focus.clone();
        let shortcut = shortcut(action, window, cx);
        let action = action.boxed_clone();

        Button::new(id)
            .debug_selector(move || id.into())
            .ghost()
            .w_full()
            .h_10()
            .px_3()
            .text_color(theme.foreground)
            .accessibility_label(label)
            .child(icon.size_4().flex_none())
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex_wrap()
                    .gap_2()
                    .overflow_hidden()
                    // Let the shortcut wrap out of sight before truncating the action.
                    .child(
                        h_flex()
                            .flex_grow(1.)
                            .min_w_0()
                            .h_full()
                            .child(div().truncate().child(label)),
                    )
                    .children(shortcut),
            )
            .on_click(move |_, window, cx| focus.dispatch_action(action.as_ref(), window, cx))
    };

    v_flex()
        .debug_selector(|| "tabs-placeholder".into())
        .size_full()
        .px_4()
        .items_center()
        .justify_center()
        .child(
            v_flex()
                .w_full()
                .max_w(rems(24.))
                .child(
                    h_flex()
                        .justify_center()
                        .gap_3()
                        .mb_6()
                        .child(
                            Icon::default()
                                .path("icons/logo.svg")
                                .size_12()
                                .text_color(theme.primary),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_2xl()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Request Eagle"),
                        ),
                )
                .child(
                    v_flex()
                        .p_1()
                        .rounded(theme.radius_tokens().lg)
                        .border_1()
                        .border_color(theme.border)
                        .bg(theme.muted.opacity(0.45))
                        .children(requests.map(row)),
                )
                .child(v_flex().mt_2().px_1().children(commands.map(row))),
        )
}

/// The keycaps of the shortcut that runs `action` in the workspace, if it has one.
fn shortcut(action: &dyn Action, window: &Window, cx: &App) -> Option<AnyElement> {
    let context = KeyContext::parse("Workspace").ok()?;
    let binding = window.highest_precedence_binding_for_action_in_context(action, context)?;

    Some(
        h_flex()
            .flex_none()
            .h_full()
            .gap_1()
            .children(
                binding
                    .keystrokes()
                    .iter()
                    .map(|stroke| shortcut_keycaps(stroke.as_keystroke(), cx)),
            )
            .into_any_element(),
    )
}
