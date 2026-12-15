use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AppContext, ClipboardItem, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    PromptButton, PromptLevel, Render, StatefulInteractiveElement, Styled, Subscription, Window,
    WindowControlArea, WindowId, div, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::select::{SelectEvent, SelectState};
use gpui_component::spinner::Spinner;
use yt_dlp_core::DownloadService;
use yt_dlp_core::types::{DependencyStatus, DownloadProgress};

use super::download_card::{self, FormatList};
use super::model::download_form::{DownloadForm, FetchStart, Submission, is_fetchable_paste};
use super::model::downloads::Downloads;
use super::style::{TOOLBAR_HEIGHT, TOOLBAR_LEADING_INSET, icon, icon_button};
use super::theme::Palette;
use super::{dependency_screen, queue};
use crate::assets::Icon;

pub struct MainView {
    service: Result<Arc<DownloadService>, String>,
    dependencies: Option<DependencyStatus>,
    downloads: Downloads,
    form: DownloadForm,
    url_input: UrlInput,
    format_select: Option<FormatSelect>,
}

/// Window-bound like `FormatSelect`: the input's focus handling belongs to the window it was built in.
struct UrlInput {
    state: Entity<InputState>,
    window: WindowId,
    _events: Subscription,
}

/// The select is rebuilt whenever the fetched result changes, since replacing its items needs
/// a window that may not exist when the fetch completes.
pub(super) struct FormatSelect {
    pub(super) state: Entity<SelectState<FormatList>>,
    /// The window is part of the key: the select's blur handling is bound to the window it was
    /// built in, and that window is gone once the main window is closed and reopened.
    shown_for: ((u64, bool), WindowId),
    _events: Subscription,
}

impl MainView {
    pub fn new(
        service: Result<Arc<DownloadService>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            service,
            dependencies: None,
            downloads: Downloads::default(),
            form: DownloadForm::default(),
            url_input: Self::new_url_input(window, cx),
            format_select: None,
        }
    }

    fn new_url_input(window: &mut Window, cx: &mut Context<Self>) -> UrlInput {
        let state =
            cx.new(|cx| InputState::new(window, cx).placeholder("Paste a video or playlist URL"));
        let events = cx.subscribe(&state, |this, input, event: &InputEvent, cx| match event {
            InputEvent::PressEnter { .. } => {
                let url = input.read(cx).value().to_string();
                this.fetch(&url, cx);
            }
            // The clear button follows whether the field is empty.
            InputEvent::Change => cx.notify(),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        UrlInput {
            state,
            window: window.window_handle().window_id(),
            _events: events,
        }
    }

    fn sync_url_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.url_input.window == window.window_handle().window_id() {
            return;
        }
        let text = self.url_input.state.read(cx).value().clone();
        self.url_input = Self::new_url_input(window, cx);
        self.url_input
            .state
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    pub fn service(&self) -> Option<Arc<DownloadService>> {
        self.service.as_ref().ok().cloned()
    }

    pub fn set_dependencies(&mut self, status: DependencyStatus, cx: &mut Context<Self>) {
        self.dependencies = Some(status);
        cx.notify();
    }

    fn reconcile(&mut self, cx: &mut Context<Self>) {
        let Ok(service) = &self.service else { return };
        match service.get_all_jobs() {
            Ok(jobs) => self.downloads.apply_snapshot(jobs),
            Err(e) => log::warn!("Cannot read the job list: {e}"),
        }
        cx.notify();
    }

    pub fn apply_progress(&mut self, progress: &DownloadProgress, cx: &mut Context<Self>) {
        if self.downloads.apply_progress(progress).is_err() {
            // The snapshot already reflects this event or a later state.
            self.reconcile(cx);
            return;
        }
        cx.notify();
    }

    fn fetch(&mut self, raw_url: &str, cx: &mut Context<Self>) {
        match self.form.begin_fetch(raw_url) {
            None => {}
            Some(FetchStart::Cached) => cx.notify(),
            Some(FetchStart::Request(id)) => self.spawn_fetch(id, raw_url.trim().to_owned(), cx),
        }
    }

    fn spawn_fetch(&mut self, id: u64, url: String, cx: &mut Context<Self>) {
        cx.notify();
        let lookup = match &self.service {
            Ok(service) => service.list_formats(url.clone()).map_err(|e| e.to_string()),
            Err(e) => Err(e.clone()),
        };
        let lookup = match lookup {
            Ok(lookup) => lookup,
            Err(e) => {
                self.form.finish_fetch(id, &url, Err(e));
                return;
            }
        };
        let handle = tokio::spawn(lookup);
        cx.spawn(async move |this, cx| {
            let result = match handle.await {
                Ok(result) => result.map_err(|e| e.to_string()),
                Err(e) => Err(format!("Format lookup stopped unexpectedly: {e}")),
            };
            let applied = this.update(cx, |this, cx| {
                this.form.finish_fetch(id, &url, result);
                cx.notify();
            });
            if let Err(e) = applied {
                log::warn!("Dropped a format lookup result: {e}");
            }
        })
        .detach();
    }

    fn paste_url(
        &mut self,
        clipboard: &ClipboardItem,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(text) = clipboard.text() else {
            return false;
        };
        let url = text.trim().to_owned();
        if !is_fetchable_paste(&url) {
            return false;
        }
        self.url_input
            .state
            .update(cx, |input, cx| input.set_value(url.clone(), window, cx));
        match self.form.begin_paste_fetch(&url) {
            FetchStart::Cached => cx.notify(),
            FetchStart::Request(id) => self.spawn_fetch(id, url, cx),
        }
        true
    }

    fn clear_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form.clear();
        self.url_input.state.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        cx.notify();
    }

    pub(super) fn download(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(service) = &self.service else { return };
        let Some(submission) = self.form.submission() else {
            return;
        };
        let added = match submission {
            Submission::Single {
                url,
                format_id,
                audio_only,
                title,
            } => service
                .add_download(url, format_id, audio_only, title)
                .map(|job| vec![job]),
            Submission::Bulk {
                urls,
                format_id,
                audio_only,
                titles,
            } => service.add_bulk_downloads(urls, format_id.as_deref(), audio_only, &titles),
        };
        match added {
            Ok(jobs) => {
                self.downloads.push_jobs(jobs);
                self.form.clear();
                self.url_input
                    .state
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
            Err(e) => self.form.submit_failed(e.to_string()),
        }
        cx.notify();
    }

    pub(super) fn cancel(&mut self, id: &str, cx: &mut Context<Self>) {
        let Ok(service) = &self.service else { return };
        match service.cancel_download(id) {
            Ok(()) => self.downloads.mark_cancelled(id),
            Err(e) => log::error!("Cannot stop {id}: {e}"),
        }
        cx.notify();
    }

    fn confirm_stop_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.downloads.active_count();
        if count == 0 {
            return;
        }
        let plural = if count == 1 { "" } else { "s" };
        let answer = window.prompt(
            PromptLevel::Warning,
            "Stop All Downloads",
            Some(&format!("Stop {count} active download{plural}?")),
            &[
                PromptButton::Ok("Stop All".into()),
                PromptButton::Cancel("Cancel".into()),
            ],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            if let Err(e) = this.update(cx, MainView::stop_all) {
                log::warn!("Stop All confirmed after the view was released: {e}");
            }
        })
        .detach();
    }

    fn stop_all(&mut self, cx: &mut Context<Self>) {
        let Ok(service) = &self.service else { return };
        match service.cancel_all() {
            Ok(_) => self.downloads.mark_all_cancelled(),
            Err(e) => log::error!("Cannot stop all downloads: {e}"),
        }
        cx.notify();
    }

    fn clear_finished(&mut self, cx: &mut Context<Self>) {
        let Ok(service) = &self.service else { return };
        match service.clear_completed() {
            Ok(_) => self.downloads.remove_finished(),
            Err(e) => log::error!("Cannot clear finished downloads: {e}"),
        }
        cx.notify();
    }

    pub(super) fn form(&self) -> &DownloadForm {
        &self.form
    }

    pub(super) fn form_mut(&mut self) -> &mut DownloadForm {
        &mut self.form
    }

    pub(super) fn format_select(&self) -> Option<&FormatSelect> {
        self.format_select.as_ref()
    }

    fn sync_format_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(info) = self.form.video_info() else {
            self.format_select = None;
            return;
        };
        if info.is_playlist {
            self.format_select = None;
            return;
        }
        let key = (self.form.result_key(), window.window_handle().window_id());
        if self
            .format_select
            .as_ref()
            .is_some_and(|s| s.shown_for == key)
        {
            return;
        }
        let items = download_card::format_list(&info.formats);
        let selected = self.form.format().clone();
        let state = cx.new(|cx| {
            let mut state = SelectState::new(items, None, window, cx);
            state.set_selected_value(&selected, window, cx);
            state
        });
        let events = cx.subscribe(&state, |this, _, event: &SelectEvent<FormatList>, cx| {
            let SelectEvent::Confirm(Some(choice)) = event else {
                return;
            };
            this.form.set_format(choice.clone());
            cx.notify();
        });
        self.format_select = Some(FormatSelect {
            state,
            shown_for: key,
            _events: events,
        });
    }

    fn render_toolbar(&self, p: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let has_text = !self.url_input.state.read(cx).value().is_empty();
        let active = self.downloads.active_count() > 0;
        let finished = self.downloads.finished_count() > 0;
        let view = cx.entity().downgrade();

        let url_capsule = div()
            .flex()
            .items_center()
            .flex_1()
            .min_w_0()
            .max_w(px(520.))
            .mx_auto()
            .h(px(32.))
            .pl(px(12.))
            .pr(px(4.))
            .gap(px(6.))
            .rounded_full()
            .bg(p.fill)
            .child(icon(Icon::Link, 14., p.secondary_label))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.url_input.state)
                        .appearance(false)
                        .on_paste(move |clipboard, window, cx| {
                            view.update(cx, |this, cx| this.paste_url(clipboard, window, cx))
                                .unwrap_or(false)
                        }),
                ),
            )
            .when(self.form.loading(), |el| el.child(Spinner::new()))
            .when(has_text, |el| {
                el.child(
                    div()
                        .id("clear-url")
                        .size(px(24.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(Icon::XCircleFill, 16., p.tertiary_label))
                        .on_click(cx.listener(|this, _, window, cx| this.clear_url(window, cx))),
                )
            });

        let actions = div()
            .flex()
            .items_center()
            .p(px(2.))
            .rounded_full()
            .bg(p.fill)
            .child(icon_button(
                "stop-all",
                Icon::StopCircle,
                "Stop All Downloads",
                active,
                p,
                cx.listener(|this, _, window, cx| this.confirm_stop_all(window, cx)),
            ))
            .child(icon_button(
                "clear-finished",
                Icon::Broom,
                "Clear Finished Downloads",
                finished,
                p,
                cx.listener(|this, _, _, cx| this.clear_finished(cx)),
            ));

        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(TOOLBAR_HEIGHT))
            .flex()
            .items_center()
            .gap(px(12.))
            .pl(px(TOOLBAR_LEADING_INSET))
            .pr(px(12.))
            .bg(p.glass_bg)
            .border_b_1()
            .border_color(p.separator)
            .window_control_area(WindowControlArea::Drag)
            .child(url_capsule)
            .child(actions)
    }
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::global(cx);
        let root = div()
            .size_full()
            .relative()
            .bg(p.window_bg)
            .text_color(p.label)
            .text_size(px(13.));

        let service = match &self.service {
            Ok(service) => service,
            Err(error) => return root.child(dependency_screen::couldnt_start(&p, error)),
        };
        if !service.is_ready() {
            return root.child(match &self.dependencies {
                Some(dependencies) => dependency_screen::missing_tools(&p, dependencies),
                None => dependency_screen::starting(&p),
            });
        }

        self.sync_url_input(window, cx);
        self.sync_format_select(window, cx);
        let card = download_card::render(self, &p, cx);
        let queue = queue::render(&self.downloads, &p, cx);
        root.child(
            div().id("content").size_full().overflow_y_scroll().child(
                div()
                    .min_h_full()
                    .flex()
                    .flex_col()
                    .max_w(px(760.))
                    .mx_auto()
                    .pt(px(TOOLBAR_HEIGHT + 20.))
                    .px(px(20.))
                    .pb(px(24.))
                    .children(card)
                    .child(queue),
            ),
        )
        .child(self.render_toolbar(&p, cx))
    }
}
