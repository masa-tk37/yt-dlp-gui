use std::collections::HashMap;

use yt_dlp_core::types::{DownloadProgress, Job, JobStatus};

#[derive(Debug, Clone)]
pub struct JobRow {
    pub job: Job,
    pub phase: Option<String>,
}

#[derive(Debug, Default)]
pub struct Downloads {
    rows: Vec<JobRow>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct UnknownJob;

impl Downloads {
    #[must_use]
    pub fn rows(&self) -> &[JobRow] {
        &self.rows
    }

    pub fn push_jobs(&mut self, jobs: impl IntoIterator<Item = Job>) {
        self.rows
            .extend(jobs.into_iter().map(|job| JobRow { job, phase: None }));
    }

    pub fn apply_progress(&mut self, p: &DownloadProgress) -> Result<(), UnknownJob> {
        let row = self
            .rows
            .iter_mut()
            .find(|r| r.job.id == p.job_id)
            .ok_or(UnknownJob)?;
        let job = &mut row.job;
        job.status = p.status.clone();
        // Phase events (merging, extracting audio) carry no progress of their own.
        if p.phase.is_none() {
            job.apply_progress(p);
        }
        row.phase.clone_from(&p.phase);
        if p.error.is_some() {
            job.error.clone_from(&p.error);
        }
        Ok(())
    }

    pub fn apply_snapshot(&mut self, snapshot: Vec<Job>) {
        let existing = std::mem::take(&mut self.rows);
        let in_snapshot = |id: &str| snapshot.iter().any(|j| j.id == id);
        let mut rows: Vec<JobRow> = existing
            .iter()
            .filter(|r| !in_snapshot(&r.job.id) && !r.job.status.is_terminal())
            .cloned()
            .collect();
        let mut by_id: HashMap<String, JobRow> = existing
            .into_iter()
            .map(|r| (r.job.id.clone(), r))
            .collect();
        for job in snapshot {
            let row = by_id.remove(&job.id).unwrap_or(JobRow { job, phase: None });
            rows.push(row);
        }
        self.rows = rows;
    }

    pub fn mark_cancelled(&mut self, id: &str) {
        if let Some(r) = self.rows.iter_mut().find(|r| r.job.id == id)
            && !r.job.status.is_terminal()
        {
            r.job.status = JobStatus::Cancelled;
        }
    }

    pub fn mark_all_cancelled(&mut self) {
        for r in &mut self.rows {
            if !r.job.status.is_terminal() {
                r.job.status = JobStatus::Cancelled;
            }
        }
    }

    pub fn remove_finished(&mut self) {
        self.rows.retain(|r| !r.job.status.is_terminal());
    }

    #[must_use]
    pub fn active_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| !r.job.status.is_terminal())
            .count()
    }

    #[must_use]
    pub fn finished_count(&self) -> usize {
        self.rows.len() - self.active_count()
    }
}

fn status_label(status: &JobStatus) -> &'static str {
    match status {
        JobStatus::Pending => "Waiting",
        JobStatus::Downloading => "Downloading",
        JobStatus::Completed => "Done",
        JobStatus::Failed => "Failed",
        JobStatus::Cancelled => "Stopped",
    }
}

#[must_use]
pub fn detail_text(row: &JobRow) -> String {
    let job = &row.job;
    match job.status {
        JobStatus::Failed => return job.error.clone().unwrap_or_else(|| "Failed".into()),
        JobStatus::Downloading => {}
        _ => return status_label(&job.status).into(),
    }
    if let Some(phase) = &row.phase
        && job.progress.is_none_or(|p| p == 0.0)
    {
        return phase.clone();
    }
    [
        job.progress.map(|p| format!("{p:.1}%")),
        job.speed.clone(),
        job.eta.as_ref().map(|e| format!("{e} remaining")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" — ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: &str, status: JobStatus) -> Job {
        Job {
            id: id.into(),
            url: format!("https://example.com/{id}"),
            title: None,
            format_id: None,
            audio_only: false,
            status,
            progress: None,
            speed: None,
            eta: None,
            filename: None,
            error: None,
            created_at: String::new(),
            completed_at: None,
            seq: 0,
        }
    }

    fn event(id: &str, status: JobStatus) -> DownloadProgress {
        DownloadProgress {
            job_id: id.into(),
            status,
            ..Default::default()
        }
    }

    fn with(jobs: Vec<Job>) -> Downloads {
        let mut d = Downloads::default();
        d.push_jobs(jobs);
        d
    }

    #[test]
    fn progress_event_updates_fields_and_keeps_previous_speed_when_empty() {
        let mut d = with(vec![job("a", JobStatus::Downloading)]);
        let mut p = event("a", JobStatus::Downloading);
        p.progress = 12.5;
        p.speed = "1.0MiB/s".into();
        p.eta = "00:10".into();
        d.apply_progress(&p).unwrap();

        let mut p2 = event("a", JobStatus::Downloading);
        p2.progress = 50.0;
        d.apply_progress(&p2).unwrap();

        let j = &d.rows()[0].job;
        assert_eq!(j.progress, Some(50.0));
        assert_eq!(j.speed.as_deref(), Some("1.0MiB/s"));
        assert_eq!(j.eta.as_deref(), Some("00:10"));
    }

    #[test]
    fn phase_event_keeps_progress_and_the_next_progress_event_clears_phase() {
        let mut d = with(vec![job("a", JobStatus::Downloading)]);
        let mut p = event("a", JobStatus::Downloading);
        p.progress = 100.0;
        d.apply_progress(&p).unwrap();

        let mut phase = event("a", JobStatus::Downloading);
        phase.phase = Some("Merging…".into());
        d.apply_progress(&phase).unwrap();
        assert_eq!(d.rows()[0].job.progress, Some(100.0));
        assert_eq!(d.rows()[0].phase.as_deref(), Some("Merging…"));

        d.apply_progress(&event("a", JobStatus::Completed)).unwrap();
        assert_eq!(d.rows()[0].phase, None);
        assert_eq!(d.rows()[0].job.status, JobStatus::Completed);
    }

    #[test]
    fn error_is_kept_when_a_later_event_has_none() {
        let mut d = with(vec![job("a", JobStatus::Downloading)]);
        let mut failed = event("a", JobStatus::Failed);
        failed.error = Some("boom".into());
        d.apply_progress(&failed).unwrap();
        d.apply_progress(&event("a", JobStatus::Failed)).unwrap();
        assert_eq!(d.rows()[0].job.error.as_deref(), Some("boom"));
    }

    #[test]
    fn immediate_completion_is_applied_when_the_row_was_pushed_first() {
        let mut d = with(vec![job("a", JobStatus::Pending)]);
        d.apply_progress(&event("a", JobStatus::Downloading))
            .unwrap();
        d.apply_progress(&event("a", JobStatus::Completed)).unwrap();
        assert_eq!(d.rows()[0].job.status, JobStatus::Completed);
    }

    #[test]
    fn immediate_failure_is_applied() {
        let mut d = with(vec![job("a", JobStatus::Pending)]);
        let mut failed = event("a", JobStatus::Failed);
        failed.error = Some("Video unavailable".into());
        d.apply_progress(&failed).unwrap();
        assert_eq!(detail_text(&d.rows()[0]), "Video unavailable");
    }

    #[test]
    fn unknown_job_event_is_reported_not_dropped_silently() {
        let mut d = Downloads::default();
        assert_eq!(
            d.apply_progress(&event("ghost", JobStatus::Completed)),
            Err(UnknownJob)
        );
    }

    #[test]
    fn completion_queued_behind_clear_finished_still_lands() {
        let mut d = with(vec![job("a", JobStatus::Downloading)]);
        d.remove_finished();
        d.apply_progress(&event("a", JobStatus::Completed)).unwrap();
        assert_eq!(d.rows()[0].job.status, JobStatus::Completed);
        d.remove_finished();
        assert!(d.rows().is_empty());
    }

    #[test]
    fn snapshot_adds_unknown_jobs_and_keeps_existing_rows_and_optimistic_ones() {
        let mut d = with(vec![
            job("kept", JobStatus::Downloading),
            job("optimistic", JobStatus::Pending),
            job("gone", JobStatus::Completed),
        ]);
        d.rows[0].phase = Some("Merging…".into());
        d.apply_snapshot(vec![
            job("kept", JobStatus::Pending),
            job("new", JobStatus::Completed),
        ]);

        let ids: Vec<_> = d.rows().iter().map(|r| r.job.id.as_str()).collect();
        assert_eq!(ids, ["optimistic", "kept", "new"]);
        assert_eq!(d.rows()[1].job.status, JobStatus::Downloading);
        assert_eq!(d.rows()[1].phase.as_deref(), Some("Merging…"));
    }

    #[test]
    fn cancel_marks_only_unfinished_rows() {
        let mut d = with(vec![
            job("a", JobStatus::Downloading),
            job("b", JobStatus::Completed),
            job("c", JobStatus::Pending),
        ]);
        d.mark_cancelled("b");
        assert_eq!(d.rows()[1].job.status, JobStatus::Completed);
        d.mark_all_cancelled();
        assert_eq!(d.rows()[0].job.status, JobStatus::Cancelled);
        assert_eq!(d.rows()[2].job.status, JobStatus::Cancelled);
        assert_eq!(d.active_count(), 0);
        assert_eq!(d.finished_count(), 3);
    }

    #[test]
    fn detail_text_for_downloading_rows() {
        let mut row = JobRow {
            job: job("a", JobStatus::Downloading),
            phase: None,
        };
        assert_eq!(detail_text(&row), "");
        row.phase = Some("Preparing…".into());
        assert_eq!(detail_text(&row), "Preparing…");
        row.job.progress = Some(0.0);
        assert_eq!(detail_text(&row), "Preparing…");
        row.job.progress = Some(42.26);
        row.job.speed = Some("2.0MiB/s".into());
        row.job.eta = Some("00:05".into());
        assert_eq!(detail_text(&row), "42.3% — 2.0MiB/s — 00:05 remaining");
        row.phase = None;
        row.job.progress = Some(0.0);
        row.job.speed = None;
        row.job.eta = None;
        assert_eq!(detail_text(&row), "0.0%");
    }

    #[test]
    fn detail_text_for_other_statuses() {
        let row = |s| JobRow {
            job: job("a", s),
            phase: None,
        };
        assert_eq!(detail_text(&row(JobStatus::Pending)), "Waiting");
        assert_eq!(detail_text(&row(JobStatus::Completed)), "Done");
        assert_eq!(detail_text(&row(JobStatus::Cancelled)), "Stopped");
        assert_eq!(detail_text(&row(JobStatus::Failed)), "Failed");
    }
}
