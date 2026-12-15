use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq)]
pub enum JobStatus {
    #[default]
    Pending,
    Downloading,
    Completed,
    Failed,
    Cancelled,
}

impl JobStatus {
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            JobStatus::Completed | JobStatus::Failed | JobStatus::Cancelled
        )
    }
}

#[derive(Debug, Clone)]
pub struct Job {
    pub id: String,
    pub url: String,
    pub title: Option<String>,
    pub format_id: Option<String>,
    pub audio_only: bool,
    pub status: JobStatus,
    pub progress: Option<f64>,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub filename: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
    pub completed_at: Option<String>,
    /// Insertion order; `created_at` can tie within one bulk add.
    pub seq: u64,
}

impl Job {
    /// Snapshot of this job's state as a status-change event.
    #[must_use]
    pub fn progress_event(&self) -> DownloadProgress {
        DownloadProgress {
            job_id: self.id.clone(),
            status: self.status.clone(),
            progress: self.progress.unwrap_or(0.0),
            filename: self.filename.clone().unwrap_or_default(),
            error: self.error.clone(),
            ..Default::default()
        }
    }

    pub fn apply_progress(&mut self, progress: &DownloadProgress) {
        self.progress = Some(progress.progress);
        if !progress.speed.is_empty() {
            self.speed = Some(progress.speed.clone());
        }
        if !progress.eta.is_empty() {
            self.eta = Some(progress.eta.clone());
        }
        if progress.filename.is_empty() {
            return;
        }
        // yt-dlp reports the pre-conversion name; audio jobs end up as MP3.
        self.filename = Some(if self.audio_only {
            let stem = Path::new(&progress.filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&progress.filename);
            format!("{stem}.mp3")
        } else {
            progress.filename.clone()
        });
    }
}

#[derive(Debug, Clone, Default)]
pub struct DownloadProgress {
    pub job_id: String,
    pub status: JobStatus,
    pub progress: f64,
    pub speed: String,
    pub eta: String,
    pub filename: String,
    pub total_bytes: Option<u64>,
    pub total_bytes_estimate: Option<u64>,
    pub downloaded_bytes: Option<u64>,
    pub phase: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Format {
    pub format_id: String,
    pub ext: String,
    pub resolution: Option<String>,
    pub filesize: Option<u64>,
    pub vcodec: Option<String>,
    pub acodec: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PlaylistEntry {
    pub url: String,
    pub title: String,
    pub duration: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct VideoInfo {
    pub title: String,
    pub formats: Vec<Format>,
    pub is_playlist: bool,
    pub entries: Option<Vec<PlaylistEntry>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub output_dir: String,
    pub max_concurrent: u32,
    pub max_playlist_items: u32,
}

#[derive(Debug, Clone)]
pub struct ToolInfo {
    pub version: String,
    pub path: String,
}

#[derive(Debug, Clone)]
pub struct DependencyStatus {
    pub ytdlp: Option<ToolInfo>,
    pub ffmpeg: Option<ToolInfo>,
}
