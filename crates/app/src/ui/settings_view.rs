use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Window, div, px,
};
use gpui_component::button::Button;
use gpui_component::input::{InputEvent, InputState, NumberInput, NumberInputEvent, StepAction};
use yt_dlp_core::DownloadService;
use yt_dlp_core::types::{DependencyStatus, Settings, ToolInfo};

use super::CloseWindow;
use super::model::settings_draft::{Commit, NumberField, commit_number, step_number};
use super::selectable_text::selectable_text;
use super::style::{group_box, group_heading, row_divider, secondary_text};
use super::theme::Palette;
use crate::platform::folder_panel;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Field {
    OutputDir,
    Number(NumberField),
}

pub struct SettingsView {
    service: Option<Arc<DownloadService>>,
    settings: Option<Settings>,
    dependencies: Option<DependencyStatus>,
    errors: HashMap<Field, String>,
    max_concurrent: Entity<InputState>,
    max_playlist_items: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl SettingsView {
    pub fn new(
        service: Option<Arc<DownloadService>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = service.as_ref().map(|s| s.settings());
        let mut subscriptions = Vec::new();
        let mut number_input = |field: NumberField| {
            let value = settings
                .as_ref()
                .map_or_else(String::new, |s| field.get(s).to_string());
            let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
            subscriptions.push(cx.subscribe_in(
                &input,
                window,
                move |this, input, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        let raw = input.read(cx).value().to_string();
                        this.commit_number(field, &raw, window, cx);
                    }
                },
            ));
            subscriptions.push(cx.subscribe_in(
                &input,
                window,
                move |this, input, event: &NumberInputEvent, window, cx| {
                    let NumberInputEvent::Step(action) = event;
                    this.step(field, input, *action, window, cx);
                },
            ));
            input
        };
        let max_concurrent = number_input(NumberField::MaxConcurrent);
        let max_playlist_items = number_input(NumberField::MaxPlaylistItems);

        if let Some(service) = service.clone() {
            cx.spawn(async move |this, cx| {
                let status = cx
                    .background_spawn(async move { service.dependency_status() })
                    .await;
                let shown = this.update(cx, |this, cx| {
                    this.dependencies = Some(status);
                    cx.notify();
                });
                if let Err(e) = shown {
                    log::debug!("Settings closed before the tool check finished: {e}");
                }
            })
            .detach();
        }

        Self {
            service,
            settings,
            dependencies: None,
            errors: HashMap::new(),
            max_concurrent,
            max_playlist_items,
            _subscriptions: subscriptions,
        }
    }

    fn input(&self, field: NumberField) -> &Entity<InputState> {
        match field {
            NumberField::MaxConcurrent => &self.max_concurrent,
            NumberField::MaxPlaylistItems => &self.max_playlist_items,
        }
    }

    fn step(
        &mut self,
        field: NumberField,
        input: &Entity<InputState>,
        action: StepAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(settings) = &self.settings else {
            return;
        };
        let delta = match action {
            StepAction::Increment => 1,
            StepAction::Decrement => -1,
        };
        let raw = input.read(cx).value().to_string();
        let next = step_number(field, &raw, settings, delta).to_string();
        input.update(cx, |input, cx| input.set_value(next.clone(), window, cx));
        self.commit_number(field, &next, window, cx);
    }

    fn commit_number(
        &mut self,
        field: NumberField,
        raw: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(settings) = &self.settings else {
            return;
        };
        match commit_number(field, raw, settings) {
            Commit::Unchanged => {}
            Commit::Revert(shown) => self.show_number(field, shown, window, cx),
            Commit::Save(value) => {
                self.save(Field::Number(field), |service| match field {
                    NumberField::MaxConcurrent => service.update_settings(None, Some(value), None),
                    NumberField::MaxPlaylistItems => {
                        service.update_settings(None, None, Some(value))
                    }
                });
                if let Some(settings) = &self.settings {
                    self.show_number(field, field.get(settings).to_string(), window, cx);
                }
            }
        }
        cx.notify();
    }

    fn show_number(
        &self,
        field: NumberField,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input(field)
            .update(cx, |input, cx| input.set_value(value, window, cx));
    }

    fn commit_output_dir(&mut self, picked: &Path, cx: &mut Context<Self>) {
        let Some(settings) = &self.settings else {
            return;
        };
        // Untrimmed on purpose: folder names may legitimately end in spaces.
        let dir = picked.to_string_lossy().into_owned();
        if dir != settings.output_dir {
            self.save(Field::OutputDir, |service| {
                service.update_settings(Some(dir), None, None)
            });
        }
        cx.notify();
    }

    fn save(
        &mut self,
        field: Field,
        update: impl FnOnce(&DownloadService) -> Result<Settings, yt_dlp_core::AppError>,
    ) {
        let Some(service) = &self.service else { return };
        match update(service) {
            Ok(saved) => {
                self.errors.remove(&field);
                self.settings = Some(saved);
            }
            Err(e) => {
                self.errors.insert(field, e.to_string());
            }
        }
    }

    fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let Some(start) = self.settings.as_ref().map(|s| PathBuf::from(&s.output_dir)) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let Ok(Some(picked)) = folder_panel::choose_folder(&start).await else {
                return;
            };
            if let Err(e) = this.update(cx, |this, cx| this.commit_output_dir(&picked, cx)) {
                log::warn!("Settings closed before the folder choice was saved: {e}");
            }
        })
        .detach();
    }

    /// Called before the window closes, which does not blur the focused field and so never commits it.
    pub fn flush(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for field in [NumberField::MaxConcurrent, NumberField::MaxPlaylistItems] {
            let raw = self.input(field).read(cx).value().to_string();
            self.commit_number(field, &raw, window, cx);
        }
    }

    fn close_window(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        self.flush(window, cx);
        window.remove_window();
    }

    fn render_general(
        &self,
        settings: &Settings,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let number_row = |label: &'static str, field: NumberField| {
            div()
                .child(
                    form_row()
                        .child(label)
                        .child(div().w(px(96.)).child(NumberInput::new(self.input(field)))),
                )
                .children(self.field_error(Field::Number(field), p))
        };

        div()
            .child(group_heading(p, "General"))
            .child(
                group_box(p)
                    .child(
                        form_row().child("Output Folder").child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .min_w_0()
                                .child(
                                    div()
                                        .max_w(px(220.))
                                        .min_w_0()
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis_start()
                                        .text_color(p.secondary_label)
                                        .child(settings.output_dir.clone()),
                                )
                                .child(Button::new("choose-folder").label("Choose…").on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.choose_folder(cx);
                                    }),
                                )),
                        ),
                    )
                    .child(
                        secondary_text(p)
                            .px(px(14.))
                            .pb(px(8.))
                            .mt(px(-4.))
                            .child("Must be inside your home folder."),
                    )
                    .children(self.field_error(Field::OutputDir, p))
                    .child(row_divider(p))
                    .child(number_row(
                        "Simultaneous Downloads",
                        NumberField::MaxConcurrent,
                    ))
                    .child(row_divider(p))
                    .child(number_row(
                        "Playlist Item Limit",
                        NumberField::MaxPlaylistItems,
                    )),
            )
            .into_any_element()
    }

    fn field_error(&self, field: Field, p: &Palette) -> Option<impl IntoElement> {
        let message = self.errors.get(&field)?;
        Some(
            secondary_text(p)
                .text_color(p.red)
                .px(px(14.))
                .pb(px(8.))
                .child(message.clone()),
        )
    }
}

fn form_row() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .min_h(px(44.))
        .px(px(14.))
        .py(px(8.))
}

fn render_tools(deps: &DependencyStatus, p: &Palette) -> AnyElement {
    let tool_row = |label: &'static str, tool: Option<&ToolInfo>| {
        form_row().child(label).child(
            div()
                .flex()
                .flex_col()
                .items_end()
                .min_w_0()
                .child(match tool {
                    Some(tool) => div()
                        .child(selectable_text(
                            SharedString::from(format!("{label}-version")),
                            &tool.version,
                        ))
                        .into_any_element(),
                    None => div()
                        .text_color(p.red)
                        .child("Not Found")
                        .into_any_element(),
                })
                .when_some(tool, |el, tool| {
                    el.child(
                        secondary_text(p)
                            .max_w(px(300.))
                            .truncate()
                            .child(tool.path.clone()),
                    )
                }),
        )
    };
    div()
        .child(group_heading(p, "Tools"))
        .child(
            group_box(p)
                .child(tool_row("yt-dlp", deps.ytdlp.as_ref()))
                .child(row_divider(p))
                .child(tool_row("ffmpeg", deps.ffmpeg.as_ref())),
        )
        .into_any_element()
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = Palette::global(cx);
        let root = div()
            .size_full()
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(20.))
            .bg(p.window_bg)
            .text_color(p.label)
            .text_size(px(13.))
            .on_action(cx.listener(Self::close_window));
        let Some(settings) = self.settings.clone() else {
            return root.child(
                group_box(&p)
                    .p(px(14.))
                    .text_color(p.red)
                    .child("Settings are unavailable because the app couldn’t start."),
            );
        };
        root.child(self.render_general(&settings, &p, cx))
            .children(self.dependencies.as_ref().map(|d| render_tools(d, &p)))
    }
}
