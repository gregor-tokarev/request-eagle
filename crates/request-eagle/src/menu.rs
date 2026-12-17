use gpui_kit::component::input;
use gpui_kit::{App, Menu, MenuItem, OsAction};
use workspace::actions::*;

use crate::actions::*;

pub fn init(cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        // Install after the workspace registers its shortcuts. AppKit takes a
        // snapshot of the keymap, so rebuild it when a shortcut changes.
        cx.defer(install_native_menus);
        cx.observe_global::<keybindings_service::KeybindingsService>(install_native_menus)
            .detach();
    }

    // AppMenuBar reads these when the title bar is created and looks up
    // shortcuts in the focused view each time a menu opens.
    #[cfg(not(target_os = "macos"))]
    gpui_kit::component::GlobalState::global_mut(cx)
        .set_app_menus(menus().into_iter().map(Menu::owned).collect());
}

#[cfg(target_os = "macos")]
fn install_native_menus(cx: &mut App) {
    cx.set_menus(menus());

    // The pinned GPUI backend passes an NSMenuItem to setServicesMenu:.
    // AppKit needs the NSMenu attached to that item to populate Services.
    let main = objc2::MainThreadMarker::new().expect("menus run on the main thread");
    let app = objc2_app_kit::NSApplication::sharedApplication(main);
    if let Some(services) = app
        .mainMenu()
        .and_then(|bar| bar.itemAtIndex(0))
        .and_then(|item| item.submenu())
        .and_then(|menu| menu.itemWithTitle(objc2_foundation::ns_string!("Services")))
        .and_then(|item| item.submenu())
    {
        app.setServicesMenu(Some(&services));
    }
}

fn menus() -> Vec<Menu> {
    use MenuItem::Separator;

    vec![
        #[cfg(target_os = "macos")]
        Menu::new("Request Eagle").items([
            MenuItem::action("About Request Eagle", OpenGeneralSettings),
            MenuItem::action("Check for Updates…", CheckForUpdates),
            Separator,
            MenuItem::action("Settings…", OpenSettings),
            Separator,
            MenuItem::submenu(Menu::new("Services")),
            Separator,
            MenuItem::action("Hide Request Eagle", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            Separator,
            MenuItem::action("Quit Request Eagle", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New HTTP Request", NewTab),
            MenuItem::action("New gRPC Request", NewGrpcTab),
            MenuItem::action("New WebSocket", NewWebSocketTab),
            Separator,
            MenuItem::action("New Collection", NewCollection),
            MenuItem::action("New Flow", NewFlow),
            MenuItem::action("Open Folder as Collection…", OpenCollectionFolder),
            MenuItem::action("Import…", ImportCollection),
            Separator,
            MenuItem::action("Save", SaveRequest),
            MenuItem::action("Close Tab", CloseTab),
            #[cfg(not(target_os = "macos"))]
            Separator,
            #[cfg(not(target_os = "macos"))]
            MenuItem::action("Settings…", OpenSettings),
            #[cfg(not(target_os = "macos"))]
            MenuItem::action("Exit", Quit),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", input::Undo, OsAction::Undo),
            MenuItem::os_action("Redo", input::Redo, OsAction::Redo),
            Separator,
            MenuItem::os_action("Cut", input::Cut, OsAction::Cut),
            MenuItem::os_action("Copy", input::Copy, OsAction::Copy),
            MenuItem::os_action("Paste", input::Paste, OsAction::Paste),
            MenuItem::os_action("Select All", input::SelectAll, OsAction::SelectAll),
            Separator,
            MenuItem::action("Search Collections", FocusSidebarSearch),
        ]),
        Menu::new("View").items([
            MenuItem::action("Command Palette…", ToggleCommandPalette),
            Separator,
            MenuItem::action("Toggle Sidebar", ToggleLeftSidebar),
            MenuItem::action("Toggle Git Panel", ToggleGitPanel),
            MenuItem::action("Toggle Agent Panel", workspace::ToggleAgentPanel),
            Separator,
            MenuItem::action("Toggle Full Screen", ToggleFullScreen),
        ]),
        Menu::new("Request").items([
            MenuItem::action("Send Request", SendActiveRequest),
            MenuItem::action("Focus URL", FocusUrl),
            MenuItem::action("Copy as cURL or grpcurl", CopyAsCurl),
            Separator,
            MenuItem::action("Select Environment…", OpenEnvironmentSelector),
            MenuItem::action("Cookies", OpenCookies),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action(
                if cfg!(target_os = "macos") {
                    "Zoom"
                } else {
                    "Maximize / Restore"
                },
                Zoom,
            ),
            Separator,
            MenuItem::action("Previous Tab", PreviousTab),
            MenuItem::action("Next Tab", NextTab),
        ]),
        Menu::new("Help").items([
            MenuItem::action("Request Eagle Guides", OpenGuides),
            MenuItem::action("Report an Issue…", ReportIssue),
            Separator,
            MenuItem::action("Show Logs", ShowLogs),
            #[cfg(not(target_os = "macos"))]
            MenuItem::action("Check for Updates…", CheckForUpdates),
            #[cfg(not(target_os = "macos"))]
            Separator,
            #[cfg(not(target_os = "macos"))]
            MenuItem::action("About Request Eagle", OpenGeneralSettings),
        ]),
    ]
}
