use std::path::{Path, PathBuf};

#[must_use]
pub fn find_ytdlp() -> Option<PathBuf> {
    which("yt-dlp")
}

#[must_use]
pub fn find_ffmpeg() -> Option<PathBuf> {
    which("ffmpeg")
}

#[must_use]
pub fn get_version(bin_path: &Path) -> Option<String> {
    run_for_stdout(bin_path, "--version").map(|out| out.trim().to_string())
}

/// ffmpeg uses `-version` (not `--version`) and outputs "ffmpeg version X.Y ...".
pub fn get_ffmpeg_version(bin_path: &Path) -> Option<String> {
    run_for_stdout(bin_path, "-version")?
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(2))
        .map(String::from)
}

fn run_for_stdout(bin_path: &Path, flag: &str) -> Option<String> {
    let output = std::process::Command::new(bin_path)
        .arg(flag)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

const HIDE_TOOLS_ENV: &str = "YT_DLP_GUI_HIDE_TOOLS";

fn hidden(name: &str) -> bool {
    std::env::var(HIDE_TOOLS_ENV).is_ok_and(|v| v.split(',').any(|t| t.trim() == name))
}

fn which(name: &str) -> Option<PathBuf> {
    if hidden(name) {
        return None;
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        let candidate = std::env::split_paths(&path_var)
            .map(|dir| dir.join(name))
            .find(|p| p.is_file());
        if candidate.is_some() {
            return candidate;
        }
    }

    // Fallback for macOS GUI apps that may not inherit shell PATH
    ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"]
        .iter()
        .map(|dir| PathBuf::from(dir).join(name))
        .find(|p| p.is_file())
}
