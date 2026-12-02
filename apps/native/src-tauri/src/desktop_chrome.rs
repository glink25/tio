use serde::Serialize;
use tauri::{Emitter, EventTarget, WebviewWindow};

#[derive(Serialize)]
pub struct ChromeState {
    layout: &'static str,
    left: f64,
    right: f64,
    height: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    center: Option<f64>,
}

impl ChromeState {
    fn system() -> Self {
        Self {
            layout: "system",
            left: 0.,
            right: 0.,
            height: 0.,
            center: None,
        }
    }
}

pub fn install_app_menu(app: &tauri::AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem, MenuItemKind, WINDOW_SUBMENU_ID};
    use tauri::Manager;

    const NEW_WINDOW: &str = "tio-new-window";
    let menu = app.menu().map_or_else(|| Menu::default(app), Ok)?;
    if let Some(MenuItemKind::Submenu(window_menu)) = menu.get(WINDOW_SUBMENU_ID) {
        let item = MenuItem::with_id(
            app,
            NEW_WINDOW,
            "New Window",
            true,
            Some("CmdOrCtrl+Shift+N"),
        )?;
        window_menu.prepend(&item)?;
    }
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id() == NEW_WINDOW {
            if let Some(window) = app
                .webview_windows()
                .into_values()
                .find(|window| window.is_focused().unwrap_or(false))
            {
                let _ = window.emit_to(
                    EventTarget::webview_window(window.label()),
                    "tio:desktop-chrome",
                    "new-window",
                );
            }
        }
    });
    Ok(())
}

// AppKit geometry is in logical points, the same coordinate scale as the WebView.
fn mac_chrome_state(window: &WebviewWindow) -> Option<ChromeState> {
    use objc2_app_kit::{NSWindow, NSWindowButton};

    let raw = window.ns_window().ok()?;
    // Tauri owns the NSWindow and this function runs on the AppKit main thread.
    let native = unsafe { raw.cast::<NSWindow>().as_ref()? };
    if native
        .styleMask()
        .contains(objc2_app_kit::NSWindowStyleMask::FullScreen)
    {
        return Some(ChromeState::system());
    }

    let content = native.contentView()?;
    let bounds = content.convertRect_toView(content.bounds(), None);
    let layout = native.contentLayoutRect();
    let top = bounds.origin.y + bounds.size.height;
    let close = native.standardWindowButton(NSWindowButton::CloseButton)?;
    let close_rect = close.convertRect_toView(close.bounds(), None);
    let right_edge = [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ]
    .into_iter()
    .filter_map(|kind| native.standardWindowButton(kind))
    .filter(|button| !button.isHidden())
    .map(|button| {
        let rect = button.convertRect_toView(button.bounds(), None);
        rect.origin.x + rect.size.width
    })
    .fold(close_rect.origin.x + close_rect.size.width, f64::max);

    let center = top - (close_rect.origin.y + close_rect.size.height / 2.);
    // Keep the strip below the controls even when the system's layout guide is
    // briefly out of date during a window transition.
    let height = (top - (layout.origin.y + layout.size.height)).max(top - close_rect.origin.y);
    (height > 0. && center > 0. && center < height).then_some(ChromeState {
        layout: "overlay",
        left: (right_edge - bounds.origin.x).ceil(),
        right: 0.,
        height: height.ceil(),
        center: Some(center),
    })
}

#[tauri::command]
pub fn desktop_chrome_state(window: WebviewWindow) -> ChromeState {
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    let target = window.clone();
    let scheduled = window.run_on_main_thread(move || {
        let _ = sender.send(mac_chrome_state(&target));
    });
    scheduled
        .ok()
        .and_then(|_| receiver.recv().ok())
        .flatten()
        .unwrap_or(ChromeState {
            layout: "overlay",
            left: 84.,
            right: 0.,
            height: 32.,
            center: Some(16.),
        })
}

#[tauri::command]
pub fn desktop_chrome_title(window: WebviewWindow, title: String) -> tauri::Result<()> {
    window.set_title(&title)
}
