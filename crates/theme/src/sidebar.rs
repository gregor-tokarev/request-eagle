use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

/// Fade the last row only while the sidebar list has more content below it.
/// Read the scroll position at paint time, after the list knows its bounds.
pub fn list_fade(handle: &UniformListScrollHandle) -> impl IntoElement {
    let handle = handle.clone();
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            if handle.is_scrolled_to_end() != Some(false) || bounds.size.height <= px(0.) {
                return;
            }
            // The overlay is one row high. Fade only the visible fraction
            // of a partial row, leaving complete rows at full contrast.
            let view = &handle.0.borrow().base_handle;
            let bottom = view.bounds().size.height - view.offset().y;
            let fraction = (bottom / bounds.size.height).fract();
            if fraction == 0. || fraction > 0.85 {
                return;
            }
            let height = bounds.size.height * fraction;
            let color = cx.theme().sidebar;
            window.paint_quad(fill(
                Bounds::new(
                    point(bounds.left(), bounds.bottom() - height),
                    size(bounds.size.width, height),
                ),
                linear_gradient(
                    180.,
                    linear_color_stop(color.opacity(0.), 0.),
                    linear_color_stop(color, 0.25),
                ),
            ));
        },
    )
    .absolute()
    .bottom_0()
    .w_full()
    .h_8()
}
