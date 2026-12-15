//! `AppKit` calls GPUI does not expose.

pub mod accent_color;
pub mod folder_panel;

/// The standard panel reads name, version, and icon from Info.plist.
#[cfg(target_os = "macos")]
pub fn show_about_panel() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;

    let Some(mtm) = MainThreadMarker::new() else {
        log::error!("About panel requested off the main thread");
        return;
    };
    NSApplication::sharedApplication(mtm).orderFrontStandardAboutPanel(None);
}

#[cfg(not(target_os = "macos"))]
pub fn show_about_panel() {}
