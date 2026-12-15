use std::collections::{BTreeSet, VecDeque};

use yt_dlp_core::types::{Format, PlaylistEntry, VideoInfo};

// `[ext=mp4]` alone lets AV1 through — some sources ship it in mp4 — and AV1 plays on
// Apple devices only with a hardware decoder, so the avc1/mp4a pins come first.
// HLS-only sources report `acodec: none` and `ext: mp4` for audio and offer no muxed
// format, missing every pinned rung; the `ba[ext=mp4]` and `bv*+ba` rungs catch that.
pub const MP4_FORMAT_STRING: &str = "bv*[vcodec^=avc1]+ba[acodec^=mp4a]/bv*[vcodec^=avc1]+ba[ext=mp4]/bv*[ext=mp4]+ba[ext=m4a]/b[ext=mp4]/bv*+ba/b";

const MAX_FORMAT_CACHE: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FormatChoice {
    #[default]
    Mp4Preset,
    Best,
    Audio,
    Format(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Submission {
    Single {
        url: String,
        format_id: Option<String>,
        audio_only: bool,
        title: Option<String>,
    },
    Bulk {
        urls: Vec<String>,
        format_id: Option<String>,
        audio_only: bool,
        titles: Vec<String>,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum FetchStart {
    Cached,
    /// Run yt-dlp, then pass the outcome to `finish_fetch` with this id.
    Request(u64),
}

#[derive(Debug, Default)]
struct FormatCache(VecDeque<(String, VideoInfo)>);

impl FormatCache {
    fn get(&self, url: &str) -> Option<&VideoInfo> {
        self.0.iter().find(|(u, _)| u == url).map(|(_, info)| info)
    }

    fn insert(&mut self, url: String, info: VideoInfo) {
        if let Some(entry) = self.0.iter_mut().find(|(u, _)| *u == url) {
            entry.1 = info;
            return;
        }
        if self.0.len() >= MAX_FORMAT_CACHE {
            self.0.pop_front();
        }
        self.0.push_back((url, info));
    }
}

#[derive(Debug, Default)]
pub struct DownloadForm {
    fetched_url: Option<String>,
    request_id: u64,
    loading: bool,
    video_info: Option<VideoInfo>,
    fetch_error: Option<String>,
    submit_error: Option<String>,
    format: FormatChoice,
    audio_only: bool,
    selected: BTreeSet<usize>,
    cache: FormatCache,
}

#[must_use]
pub fn is_fetchable_paste(text: &str) -> bool {
    text.starts_with("http")
}

impl DownloadForm {
    #[must_use]
    pub fn loading(&self) -> bool {
        self.loading
    }

    #[must_use]
    pub fn result_key(&self) -> (u64, bool) {
        (self.request_id, self.video_info.is_some())
    }

    #[must_use]
    pub fn video_info(&self) -> Option<&VideoInfo> {
        self.video_info.as_ref()
    }

    #[must_use]
    pub fn error(&self) -> Option<&str> {
        self.fetch_error.as_deref().or(self.submit_error.as_deref())
    }

    #[must_use]
    pub fn format(&self) -> &FormatChoice {
        &self.format
    }

    pub fn set_format(&mut self, format: FormatChoice) {
        self.format = format;
    }

    #[must_use]
    pub fn audio_only(&self) -> bool {
        self.audio_only
    }

    pub fn set_audio_only(&mut self, audio_only: bool) {
        self.audio_only = audio_only;
    }

    #[must_use]
    pub fn playlist_entries(&self) -> Option<&[PlaylistEntry]> {
        let info = self.video_info.as_ref()?;
        if !info.is_playlist {
            return None;
        }
        Some(info.entries.as_deref().unwrap_or_default())
    }

    #[must_use]
    pub fn is_selected(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }

    #[must_use]
    pub fn selected_count(&self) -> usize {
        self.selected.len()
    }

    #[must_use]
    pub fn all_selected(&self) -> bool {
        self.playlist_entries()
            .is_some_and(|e| !e.is_empty() && self.selected.len() == e.len())
    }

    pub fn toggle_entry(&mut self, index: usize) {
        if !self.selected.remove(&index) {
            self.selected.insert(index);
        }
    }

    pub fn toggle_all(&mut self) {
        let Some(len) = self.playlist_entries().map(<[_]>::len) else {
            return;
        };
        self.selected = if self.selected.len() == len {
            BTreeSet::new()
        } else {
            (0..len).collect()
        };
    }

    fn reset_result(&mut self) {
        self.request_id += 1;
        self.loading = false;
        self.video_info = None;
        self.fetch_error = None;
        self.fetched_url = None;
        self.submit_error = None;
        self.selected.clear();
        // Format IDs are per-video; a kept selection may not exist in the next result.
        self.format = FormatChoice::Mp4Preset;
    }

    pub fn clear(&mut self) {
        self.reset_result();
        self.audio_only = false;
    }

    pub fn begin_fetch(&mut self, raw_url: &str) -> Option<FetchStart> {
        let url = raw_url.trim();
        if self.loading || url.is_empty() {
            return None;
        }
        Some(self.start(url.to_owned()))
    }

    pub fn begin_paste_fetch(&mut self, url: &str) -> FetchStart {
        self.start(url.to_owned())
    }

    fn start(&mut self, url: String) -> FetchStart {
        self.reset_result();
        let cached = self.cache.get(&url).cloned();
        self.fetched_url = Some(url);
        if let Some(info) = cached {
            self.video_info = Some(info);
            return FetchStart::Cached;
        }
        self.loading = true;
        FetchStart::Request(self.request_id)
    }

    pub fn finish_fetch(&mut self, id: u64, url: &str, result: Result<VideoInfo, String>) {
        let is_current = id == self.request_id;
        match result {
            Ok(info) => {
                self.cache.insert(url.to_owned(), info.clone());
                if is_current {
                    self.video_info = Some(info);
                }
            }
            Err(e) if is_current => self.fetch_error = Some(e),
            Err(_) => {}
        }
        if is_current {
            self.loading = false;
        }
    }

    #[must_use]
    pub fn submission(&self) -> Option<Submission> {
        let url = self.fetched_url.clone()?;
        if let Some(entries) = self.playlist_entries() {
            let picked: Vec<&PlaylistEntry> = entries
                .iter()
                .enumerate()
                .filter(|(i, _)| self.selected.contains(i))
                .map(|(_, e)| e)
                .collect();
            if picked.is_empty() {
                return None;
            }
            return Some(Submission::Bulk {
                urls: picked.iter().map(|e| e.url.clone()).collect(),
                format_id: (!self.audio_only).then(|| MP4_FORMAT_STRING.to_owned()),
                audio_only: self.audio_only,
                titles: picked.iter().map(|e| e.title.clone()).collect(),
            });
        }

        let (format_id, audio_only) = match &self.format {
            FormatChoice::Audio => (None, true),
            FormatChoice::Mp4Preset => (Some(MP4_FORMAT_STRING.to_owned()), false),
            FormatChoice::Best => (None, false),
            FormatChoice::Format(id) => (Some(id.clone()), false),
        };
        Some(Submission::Single {
            url,
            format_id,
            audio_only,
            title: self.video_info.as_ref().map(|i| i.title.clone()),
        })
    }

    pub fn submit_failed(&mut self, error: String) {
        self.submit_error = Some(error);
    }
}

#[must_use]
pub fn format_label(f: &Format) -> String {
    #[expect(
        clippy::cast_precision_loss,
        reason = "display only; sizes far below 2^52 bytes"
    )]
    let size = f
        .filesize
        .filter(|&b| b > 0)
        .map(|b| format!("{:.1} MB", b as f64 / 1024.0 / 1024.0));
    let parts: Vec<String> = [
        f.resolution.clone(),
        f.note.clone(),
        Some(f.ext.clone()),
        size,
    ]
    .into_iter()
    .flatten()
    .filter(|p| !p.is_empty())
    .collect();
    if parts.is_empty() {
        f.format_id.clone()
    } else {
        parts.join(" · ")
    }
}

#[must_use]
pub fn format_duration(seconds: f64) -> String {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "durations are non-negative and far below u64::MAX"
    )]
    let total = seconds.max(0.0).floor() as u64;
    format!("{}:{:02}", total / 60, total % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(title: &str) -> VideoInfo {
        VideoInfo {
            title: title.into(),
            formats: vec![],
            is_playlist: false,
            entries: None,
        }
    }

    fn playlist(n: usize) -> VideoInfo {
        VideoInfo {
            title: "list".into(),
            formats: vec![],
            is_playlist: true,
            entries: Some(
                (0..n)
                    .map(|i| PlaylistEntry {
                        url: format!("https://example.com/{i}"),
                        title: format!("t{i}"),
                        duration: None,
                    })
                    .collect(),
            ),
        }
    }

    fn fetched(info: VideoInfo) -> DownloadForm {
        let mut f = DownloadForm::default();
        let FetchStart::Request(id) = f.begin_fetch("https://example.com/v").unwrap() else {
            panic!("expected a request");
        };
        f.finish_fetch(id, "https://example.com/v", Ok(info));
        f
    }

    #[test]
    fn blank_url_or_running_fetch_does_not_start_another() {
        let mut f = DownloadForm::default();
        assert_eq!(f.begin_fetch("   "), None);
        assert!(matches!(
            f.begin_fetch(" https://a "),
            Some(FetchStart::Request(_))
        ));
        assert!(f.loading());
        assert_eq!(f.begin_fetch("https://b"), None);
    }

    #[test]
    fn stale_response_is_cached_but_not_shown() {
        let mut f = DownloadForm::default();
        let Some(FetchStart::Request(first)) = f.begin_fetch("https://a") else {
            panic!()
        };
        let FetchStart::Request(second) = f.begin_paste_fetch("https://b") else {
            panic!()
        };
        f.finish_fetch(first, "https://a", Ok(video("A")));
        assert!(f.video_info().is_none());
        assert!(f.loading());

        f.finish_fetch(second, "https://b", Err("boom".into()));
        assert_eq!(f.error(), Some("boom"));
        assert!(!f.loading());

        assert_eq!(f.begin_paste_fetch("https://a"), FetchStart::Cached);
        assert_eq!(f.video_info().unwrap().title, "A");
        assert_eq!(f.error(), None);
    }

    #[test]
    fn cache_evicts_the_oldest_entry_past_the_limit() {
        let mut f = DownloadForm::default();
        for i in 0..=MAX_FORMAT_CACHE {
            let url = format!("https://example.com/{i}");
            let FetchStart::Request(id) = f.begin_paste_fetch(&url) else {
                panic!()
            };
            f.finish_fetch(id, &url, Ok(video(&url)));
        }
        assert!(matches!(
            f.begin_paste_fetch("https://example.com/0"),
            FetchStart::Request(_)
        ));
        assert_eq!(
            f.begin_paste_fetch("https://example.com/1"),
            FetchStart::Cached
        );
    }

    #[test]
    fn new_fetch_resets_format_and_selection_but_keeps_audio_only() {
        let mut f = fetched(playlist(3));
        f.toggle_entry(1);
        f.set_audio_only(true);
        f.set_format(FormatChoice::Format("137".into()));
        f.begin_paste_fetch("https://example.com/other");
        assert_eq!(f.selected_count(), 0);
        assert_eq!(f.format(), &FormatChoice::Mp4Preset);
        assert!(f.audio_only());
        f.clear();
        assert!(!f.audio_only());
    }

    #[test]
    fn single_video_submission_resolves_presets() {
        let mut f = fetched(video("Clip"));
        let single = |f: &DownloadForm| match f.submission() {
            Some(Submission::Single {
                format_id,
                audio_only,
                title,
                url,
            }) => (format_id, audio_only, title, url),
            other => panic!("{other:?}"),
        };

        let (fid, audio, title, url) = single(&f);
        assert_eq!(fid.as_deref(), Some(MP4_FORMAT_STRING));
        assert!(!audio);
        assert_eq!(title.as_deref(), Some("Clip"));
        assert_eq!(url, "https://example.com/v");

        f.set_format(FormatChoice::Best);
        assert_eq!(single(&f).0, None);

        f.set_format(FormatChoice::Audio);
        let (fid, audio, ..) = single(&f);
        assert_eq!((fid, audio), (None, true));

        f.set_format(FormatChoice::Format("137+140".into()));
        assert_eq!(single(&f).0.as_deref(), Some("137+140"));
    }

    #[test]
    fn playlist_submission_sends_selected_entries_in_order() {
        let mut f = fetched(playlist(3));
        assert_eq!(f.submission(), None);
        f.toggle_entry(2);
        f.toggle_entry(0);
        assert_eq!(
            f.submission(),
            Some(Submission::Bulk {
                urls: vec![
                    "https://example.com/0".into(),
                    "https://example.com/2".into()
                ],
                format_id: Some(MP4_FORMAT_STRING.into()),
                audio_only: false,
                titles: vec!["t0".into(), "t2".into()],
            })
        );
        f.set_audio_only(true);
        let Some(Submission::Bulk {
            format_id,
            audio_only,
            ..
        }) = f.submission()
        else {
            panic!()
        };
        assert_eq!((format_id, audio_only), (None, true));
    }

    #[test]
    fn toggle_all_selects_then_clears() {
        let mut f = fetched(playlist(2));
        f.toggle_all();
        assert!(f.all_selected());
        f.toggle_all();
        assert_eq!(f.selected_count(), 0);
    }

    #[test]
    fn submit_error_is_shown_and_success_clears_the_form() {
        let mut f = fetched(video("Clip"));
        f.submit_failed("Queue full".into());
        assert_eq!(f.error(), Some("Queue full"));
        f.clear();
        assert_eq!(f.error(), None);
        assert!(f.video_info().is_none());
        assert_eq!(f.submission(), None);
    }

    #[test]
    fn paste_detection() {
        assert!(is_fetchable_paste("https://youtu.be/x"));
        assert!(!is_fetchable_paste("youtu.be/x"));
    }

    #[test]
    fn labels_and_durations() {
        let f = Format {
            format_id: "137".into(),
            ext: "mp4".into(),
            resolution: Some("1920x1080".into()),
            filesize: Some(3 * 1024 * 1024 / 2),
            vcodec: None,
            acodec: None,
            note: Some("1080p".into()),
        };
        assert_eq!(format_label(&f), "1920x1080 · 1080p · mp4 · 1.5 MB");
        let bare = Format {
            ext: String::new(),
            resolution: None,
            filesize: None,
            note: None,
            ..f
        };
        assert_eq!(format_label(&bare), "137");
        let zero_size = Format {
            filesize: Some(0),
            ext: "webm".into(),
            ..bare
        };
        assert_eq!(format_label(&zero_size), "webm");
        assert_eq!(format_duration(65.9), "1:05");
        assert_eq!(format_duration(3600.0), "60:00");
    }
}
