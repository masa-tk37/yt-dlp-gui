use std::fs::{self, File};
use std::io;
use std::path::PathBuf;

use crate::BUNDLE_ID;

const LOG_FILE: &str = "yt-dlp-gui.log";
const ROTATED_LOG_FILE: &str = "yt-dlp-gui.old.log";
const MAX_LOG_BYTES: u64 = 1024 * 1024;

pub fn init() {
    let mut dispatch = fern::Dispatch::new()
        .format(|out, message, record| {
            out.finish(format_args!(
                "{} {} {}: {message}",
                chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
                record.level(),
                record.target(),
            ));
        })
        .level(log::LevelFilter::Info)
        .chain(io::stderr());
    let file_error = match open_log_file() {
        Ok(file) => {
            dispatch = dispatch.chain(file);
            None
        }
        Err(e) => Some(e),
    };
    if let Err(e) = dispatch.apply() {
        eprintln!("Logger already installed: {e}");
    }
    if let Some(e) = file_error {
        log::warn!("Logging to stderr only: {e}");
    }
    // Release builds abort on panic, so the log is the only place a crash leaves a trace.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("{info}\n{}", std::backtrace::Backtrace::force_capture());
        default_hook(info);
    }));
}

fn open_log_file() -> io::Result<File> {
    let dir = log_dir()?;
    fs::create_dir_all(&dir)?;
    let path = dir.join(LOG_FILE);
    if fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        fs::rename(&path, dir.join(ROTATED_LOG_FILE))?;
    }
    fern::log_file(path)
}

fn log_dir() -> io::Result<PathBuf> {
    let home = dirs::home_dir().ok_or_else(|| io::Error::other("no home directory"))?;
    Ok(home.join("Library/Logs").join(BUNDLE_ID))
}
