use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use tokio::sync::mpsc::UnboundedSender;

use crate::download_manager::DownloadManager;
use crate::error::AppError;
use crate::settings::SettingsStore;
use crate::types::{DependencyStatus, DownloadProgress, Job, Settings, ToolInfo, VideoInfo};
use crate::validation::{validate_format_id, validate_url};
use crate::ytdlp;
use crate::ytdlp_executor::YtdlpExecutor;

const MAX_BULK_URLS: usize = 1000;

/// Methods that add or start jobs call `tokio::spawn`, so they must run inside a Tokio runtime
/// context. Progress for every job, including status changes, is sent to `events` in the
/// order it happens.
pub struct DownloadService {
    manager: Option<Arc<Mutex<DownloadManager>>>,
    ytdlp_path: Option<PathBuf>,
    settings: Arc<Mutex<SettingsStore>>,
}

impl DownloadService {
    pub fn new(
        data_dir: &Path,
        ytdlp_path: Option<PathBuf>,
        events: UnboundedSender<DownloadProgress>,
    ) -> Result<Self, AppError> {
        let settings = Arc::new(Mutex::new(SettingsStore::new(data_dir)?));
        let manager = ytdlp_path.clone().map(|path| {
            let executor = Arc::new(YtdlpExecutor::new(path));
            Arc::new(Mutex::new(DownloadManager::new(events, executor)))
        });
        Ok(Self {
            manager,
            ytdlp_path,
            settings,
        })
    }

    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.manager.is_some()
    }

    fn manager(&self) -> Result<&Arc<Mutex<DownloadManager>>, AppError> {
        self.manager.as_ref().ok_or(AppError::YtdlpMissing)
    }

    pub fn add_download(
        &self,
        url: String,
        format_id: Option<String>,
        audio_only: bool,
        title: Option<String>,
    ) -> Result<Job, AppError> {
        validate_url(&url)?;
        if let Some(ref fid) = format_id {
            validate_format_id(fid)?;
        }

        let manager = self.manager()?;
        let job = manager.lock().add_job(url, format_id, audio_only, title)?;
        DownloadManager::try_start_pending(manager, &self.settings);
        Ok(job)
    }

    pub fn add_bulk_downloads(
        &self,
        urls: Vec<String>,
        format_id: Option<&str>,
        audio_only: bool,
        titles: &[String],
    ) -> Result<Vec<Job>, AppError> {
        if urls.len() > MAX_BULK_URLS {
            return Err(AppError::Validation(format!(
                "Too many URLs: max {MAX_BULK_URLS} allowed"
            )));
        }
        for url in &urls {
            validate_url(url)?;
        }
        if let Some(fid) = format_id {
            validate_format_id(fid)?;
        }

        let manager = self.manager()?;
        let mut jobs = Vec::with_capacity(urls.len());
        {
            let mut guard = manager.lock();
            // All-or-nothing: jobs inserted before a mid-loop failure would never be
            // returned to the caller nor started.
            guard.ensure_capacity(urls.len())?;
            for (i, url) in urls.into_iter().enumerate() {
                let title = titles.get(i).cloned();
                jobs.push(guard.add_job(url, format_id.map(str::to_owned), audio_only, title)?);
            }
        }

        DownloadManager::try_start_pending(manager, &self.settings);
        Ok(jobs)
    }

    pub fn get_all_jobs(&self) -> Result<Vec<Job>, AppError> {
        Ok(self.manager()?.lock().get_all_jobs())
    }

    pub fn cancel_download(&self, id: &str) -> Result<(), AppError> {
        self.manager()?.lock().cancel_job(id)
    }

    pub fn cancel_all(&self) -> Result<usize, AppError> {
        Ok(self.manager()?.lock().cancel_all())
    }

    pub fn clear_completed(&self) -> Result<usize, AppError> {
        Ok(self.manager()?.lock().clear_completed())
    }

    pub fn list_formats(
        &self,
        url: String,
    ) -> Result<impl Future<Output = Result<VideoInfo, AppError>> + Send + 'static, AppError> {
        validate_url(&url)?;
        let max_playlist_items = self.settings.lock().get().max_playlist_items;
        let executor = self.manager()?.lock().executor.clone();
        Ok(async move { executor.list_formats(&url, max_playlist_items).await })
    }

    #[must_use]
    pub fn settings(&self) -> Settings {
        self.settings.lock().get()
    }

    pub fn update_settings(
        &self,
        output_dir: Option<String>,
        max_concurrent: Option<u32>,
        max_playlist_items: Option<u32>,
    ) -> Result<Settings, AppError> {
        self.settings
            .lock()
            .update(output_dir, max_concurrent, max_playlist_items)
    }

    /// Runs the tools to read their versions, so call it off the UI thread. ffmpeg is looked up again because the executor resolves it per run.
    pub fn dependency_status(&self) -> DependencyStatus {
        let tool = |path: Option<PathBuf>, version: fn(&Path) -> Option<String>| {
            path.map(|p| ToolInfo {
                version: version(&p).unwrap_or_else(|| "unknown".into()),
                path: p.to_string_lossy().into(),
            })
        };
        DependencyStatus {
            ytdlp: tool(self.ytdlp_path.clone(), ytdlp::get_version),
            ffmpeg: tool(ytdlp::find_ffmpeg(), ytdlp::get_ffmpeg_version),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    fn service(ytdlp: Option<&str>) -> (DownloadService, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("yt-dlp-core-test-{}", uuid::Uuid::new_v4()));
        let (tx, _rx) = mpsc::unbounded_channel();
        let svc = DownloadService::new(&dir, ytdlp.map(PathBuf::from), tx).unwrap();
        (svc, dir)
    }

    fn urls(n: usize) -> Vec<String> {
        (0..n)
            .map(|i| format!("https://www.youtube.com/watch?v=video{i}"))
            .collect()
    }

    #[test]
    fn queue_operations_fail_without_ytdlp() {
        let (svc, dir) = service(None);
        assert!(!svc.is_ready());
        assert!(matches!(svc.get_all_jobs(), Err(AppError::YtdlpMissing)));
        assert!(matches!(
            svc.list_formats("https://www.youtube.com/watch?v=x".into()),
            Err(AppError::YtdlpMissing)
        ));
        // Settings stay usable so the settings window can still open.
        assert!(svc.settings().max_concurrent >= 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bulk_add_rejects_more_than_the_url_limit() {
        let (svc, dir) = service(Some("/usr/bin/false"));
        let err = svc
            .add_bulk_downloads(urls(MAX_BULK_URLS + 1), None, false, &[])
            .unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bulk_add_is_all_or_nothing_when_the_queue_would_overflow() {
        let (svc, dir) = service(Some("/usr/bin/false"));
        let err = svc
            .add_bulk_downloads(urls(101), None, false, &[])
            .unwrap_err();
        assert!(matches!(err, AppError::QueueFull(_)));
        assert!(svc.get_all_jobs().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bulk_add_rejects_an_invalid_url_before_adding_any() {
        let (svc, dir) = service(Some("/usr/bin/false"));
        let mut list = urls(2);
        list.push("not a url".into());
        assert!(svc.add_bulk_downloads(list, None, false, &[]).is_err());
        assert!(svc.get_all_jobs().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn bulk_add_assigns_titles_by_position() {
        let (svc, dir) = service(Some("/usr/bin/false"));
        let titles = vec!["first".to_string()];
        let jobs = svc
            .add_bulk_downloads(urls(2), Some("best"), false, &titles)
            .unwrap();
        assert_eq!(jobs[0].title.as_deref(), Some("first"));
        assert_eq!(jobs[1].title, None);
        assert_eq!(jobs[1].format_id.as_deref(), Some("best"));
        svc.cancel_all().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
