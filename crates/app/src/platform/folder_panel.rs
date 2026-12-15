use std::path::{Path, PathBuf};

use tokio::sync::oneshot;

/// `PathPromptOptions` has no start directory, so this mirrors GPUI's own `prompt_for_paths` with `setDirectoryURL` added.
#[cfg(target_os = "macos")]
pub fn choose_folder(start: &Path) -> oneshot::Receiver<Option<PathBuf>> {
    use std::cell::Cell;

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::{class, msg_send};
    use objc2_app_kit::{NSModalResponse, NSModalResponseOK, NSOpenPanel};
    use objc2_foundation::NSURL;

    let (done_tx, done_rx) = oneshot::channel();
    // AppKit can return nil here despite the nonnull annotation on `openPanel`.
    let panel: Option<Retained<NSOpenPanel>> = unsafe { msg_send![class!(NSOpenPanel), openPanel] };
    let Some(panel) = panel else {
        log::error!("macOS could not create the open panel");
        return done_rx;
    };
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setAllowsMultipleSelection(false);
    panel.setCanCreateDirectories(true);
    if let Some(url) = NSURL::from_directory_path(start) {
        panel.setDirectoryURL(Some(&url));
    }

    let done_tx = Cell::new(Some(done_tx));
    let handler = RcBlock::new({
        let panel = panel.clone();
        move |response: NSModalResponse| {
            let Some(done_tx) = done_tx.take() else {
                return;
            };
            let picked = (response == NSModalResponseOK)
                .then(|| panel.URLs().iter().find_map(|url| url.to_file_path()))
                .flatten();
            let _ = done_tx.send(picked);
        }
    });
    panel.beginWithCompletionHandler(&handler);
    done_rx
}

#[cfg(not(target_os = "macos"))]
pub fn choose_folder(_start: &Path) -> oneshot::Receiver<Option<PathBuf>> {
    oneshot::channel().1
}
