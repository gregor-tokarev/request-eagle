use gpui_kit::component::{ActiveTheme as _, Icon, TitleBar, h_flex, menu::AppMenuBar};
use gpui_kit::*;

pub struct TopPanel {
    menu_bar: Option<Entity<AppMenuBar>>,
}

impl TopPanel {
    pub fn new(cx: &mut App) -> Self {
        Self {
            menu_bar: (!cfg!(target_os = "macos")).then(|| AppMenuBar::new(cx)),
        }
    }
}

impl Render for TopPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = h_flex()
            .gap_2()
            .child(
                Icon::default()
                    .path("icons/logo.svg")
                    .size_5()
                    .text_color(cx.theme().primary),
            )
            .child("Request Eagle");
        // macOS draws the window controls over this bar. Elsewhere the title
        // bar draws them and moves the window, unless the system decorates it.
        if let Some(menu_bar) = &self.menu_bar {
            return TitleBar::new()
                // Closing the only window quits, which saves the session while
                // the window can still be read. Only Linux uses this handler.
                .on_close_window(|_, _, cx| cx.quit())
                .bg(cx.theme().tokens.title_bar.background)
                .text_sm()
                .child(title.flex_none().mr_3())
                // Keep menu clicks out of the Windows caption drag region.
                // Defer the bar so its popups paint above the active tab's
                // deferred top border.
                .child(
                    div()
                        .occlude()
                        .min_w_0()
                        .h_full()
                        .child(deferred(menu_bar.clone())),
                )
                .child(div().flex_1())
                .into_any_element();
        }

        div()
            .w_full()
            .border_b_1()
            .border_color(cx.theme().title_bar_border)
            .bg(cx.theme().tokens.title_bar.background)
            .flex()
            .flex_none()
            .items_center()
            // Match native title-bar chrome; it does not scale with content zoom.
            .h(px(34.))
            .pl_20()
            .text_sm()
            .child(title)
            .into_any_element()
    }
}
