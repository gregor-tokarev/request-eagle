use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Pixels, TitlebarOptions, WindowKind, WindowOptions, point, px, rems};

/// Minimum window side length reserving 40 x 40 rem for the workspace at the
/// active interface scale.
fn min_window_side(font_size: Pixels) -> Pixels {
    rems(40.).to_pixels(font_size)
}

pub(crate) fn use_window_options(session: &workspace::Session, cx: &mut App) -> WindowOptions {
    // Open where the window was closed, unless that display is gone. The
    // first window fills the primary display.
    let (display_id, window_bounds) = session
        .window_placement(cx)
        .or_else(|| {
            let display = cx.primary_display()?;
            Some((
                display.id(),
                workspace::maximized(display.as_ref(), display.default_bounds()),
            ))
        })
        .unzip();

    // The platform API needs pixels; reserve room for both work panes using
    // the interface scale selected when the window opens.
    let min_side = min_window_side(cx.theme().font_size);

    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(
                std::env::var("REQUEST_EAGLE_WINDOW_TITLE")
                    .unwrap_or_else(|_| "Request Eagle".into())
                    .into(),
            ),
            appears_transparent: true,
            // Native window chrome uses platform pixels.
            traffic_light_position: Some(point(px(9.0), px(9.0))),
        }),
        window_bounds,
        app_id: Some("com.egortokarev.requesteagle".into()),
        is_movable: true,
        kind: WindowKind::Normal,
        display_id,
        window_min_size: Some(gpui_kit::Size {
            width: min_side,
            height: min_side,
        }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::px;

    use super::min_window_side;

    #[test]
    fn min_window_side_scales_forty_rems_with_interface_font_size() {
        assert_eq!(min_window_side(px(12.)), px(480.));
        assert_eq!(min_window_side(px(16.)), px(640.));
        assert_eq!(min_window_side(px(24.)), px(960.));
    }
}
