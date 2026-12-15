use std::sync::Arc;

use chrono::Utc;
use parking_lot::Mutex;
use tokio::sync::mpsc::{self, UnboundedSender};

use crate::download_manager::DownloadManager;
use crate::error::AppError;
use crate::settings::SettingsStore;
use crate::types::{DownloadProgress, Job, JobStatus};

pub(crate) async fn run_job(
    job: Job,
    manager: Arc<Mutex<DownloadManager>>,
    settings_store: Arc<Mutex<SettingsStore>>,
) {
    let job_id = job.id.clone();
    let settings = settings_store.lock().get();
    let (executor, events) = {
        let m = manager.lock();
        // A cancel can land between the slot claim and this task starting. Emitting under
        // the guard keeps this event from arriving after cancel_job's "cancelled" one.
        if m.jobs
            .get(&job_id)
            .is_some_and(|j| j.status == JobStatus::Downloading)
        {
            let _ = m.events.send(DownloadProgress {
                job_id: job_id.clone(),
                status: JobStatus::Downloading,
                ..Default::default()
            });
        }
        (m.executor.clone(), m.events.clone())
    };

    let (tx, rx) = mpsc::channel::<DownloadProgress>(128);

    let fwd_task = tokio::spawn(forward_progress(
        rx,
        manager.clone(),
        events.clone(),
        job_id.clone(),
    ));
    let result = executor.execute(&job, &settings, tx).await;
    let _ = fwd_task.await;

    if let Some(p) = finalize_job(&result, &manager, &job_id) {
        let _ = events.send(p);
    }
    executor.release(&job_id);

    DownloadManager::try_start_pending(&manager, &settings_store);
}

async fn forward_progress(
    mut rx: mpsc::Receiver<DownloadProgress>,
    manager: Arc<Mutex<DownloadManager>>,
    events: UnboundedSender<DownloadProgress>,
    job_id: String,
) {
    while let Some(progress) = rx.recv().await {
        // Output still buffered after a cancel would otherwise flip the UI back to
        // "downloading", and finalize_job emits nothing for a cancelled job to undo it.
        // The guard is held across emit so this cannot land after cancel_job's event.
        if let Some(j) = manager.lock().jobs.get_mut(&job_id)
            && j.status == JobStatus::Downloading
        {
            if progress.phase.is_none() {
                j.apply_progress(&progress);
            }
            let _ = events.send(progress);
        }
    }
}

fn finalize_job(
    result: &Result<Option<String>, AppError>,
    manager: &Mutex<DownloadManager>,
    job_id: &str,
) -> Option<DownloadProgress> {
    let mut m = manager.lock();
    let j = m.jobs.get_mut(job_id)?;

    if j.status == JobStatus::Cancelled {
        return None;
    }

    match result {
        Ok(merged_filename) => {
            if let Some(f) = merged_filename {
                j.filename = Some(f.clone());
            }
            j.status = JobStatus::Completed;
            j.completed_at = Some(Utc::now().to_rfc3339());
            j.progress = Some(100.0);
            Some(j.progress_event())
        }
        Err(e) => {
            let error_msg = e.to_string();
            log::error!("Download failed for job {job_id}: {error_msg}");
            j.status = JobStatus::Failed;
            j.error = Some(error_msg);
            Some(j.progress_event())
        }
    }
}
