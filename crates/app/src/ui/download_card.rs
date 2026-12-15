use std::ops::Range;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ListSizingBehavior,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, px, uniform_list,
};
use gpui_component::Disableable;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::checkbox::Checkbox;
use gpui_component::searchable_list::{SearchableGroup, SearchableListItem, SearchableVec};
use gpui_component::select::Select;
use yt_dlp_core::types::{Format, PlaylistEntry};

use super::main_view::MainView;
use super::model::download_form::{FormatChoice, format_duration, format_label};
use super::selectable_text::selectable_text;
use super::style::{group_box, icon, secondary_text};
use super::theme::Palette;
use crate::assets::Icon;

#[derive(Debug, Clone)]
pub struct FormatItem {
    title: SharedString,
    value: FormatChoice,
}

impl SearchableListItem for FormatItem {
    type Value = FormatChoice;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.value
    }
}

pub type FormatList = SearchableVec<SearchableGroup<FormatItem>>;

pub fn format_list(formats: &[Format]) -> FormatList {
    let item = |title: &str, value| FormatItem {
        title: SharedString::from(title.to_owned()),
        value,
    };
    SearchableVec::new(vec![
        SearchableGroup::new("Presets").items([
            item("MP4 (H.264 + AAC preferred)", FormatChoice::Mp4Preset),
            item("Best Quality (any codec)", FormatChoice::Best),
            item("Audio Only (MP3)", FormatChoice::Audio),
        ]),
        SearchableGroup::new("Formats").items(
            formats
                .iter()
                .map(|f| item(&format_label(f), FormatChoice::Format(f.format_id.clone()))),
        ),
    ])
}

pub fn render(view: &MainView, p: &Palette, cx: &mut Context<MainView>) -> Option<AnyElement> {
    let form = view.form();
    let info = form.video_info();
    let error = form.error();
    if info.is_none() && error.is_none() {
        return None;
    }

    let mut card = group_box(p).p(px(14.)).mb(px(20.)).flex().flex_col();
    if let Some(error) = error {
        card = card.child(
            div()
                .flex()
                .items_start()
                .gap(px(8.))
                .when(info.is_some(), |el| el.mb(px(12.)))
                .child(
                    div()
                        .mt(px(1.))
                        .child(icon(Icon::WarningCircleFill, 16., p.red)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(selectable_text("fetch-error", error)),
                ),
        );
    }
    let Some(info) = info else {
        return Some(card.into_any_element());
    };

    let entries = form.playlist_entries();
    let header = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .mb(px(12.))
        .child(icon(
            if entries.is_some() {
                Icon::Playlist
            } else {
                Icon::FilmStrip
            },
            20.,
            p.accent,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .child(info.title.clone()),
        )
        .when_some(entries, |el, entries| {
            el.child(
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.secondary_label)
                    .bg(p.fill)
                    .rounded_full()
                    .px(px(8.))
                    .py(px(1.))
                    .child(format!("Playlist · {}", entries.len())),
            )
        });

    let body = match entries {
        Some(entries) => render_playlist(view, entries, p, cx),
        None => render_single(view, p, cx),
    };
    Some(card.child(header).child(body).into_any_element())
}

fn render_single(view: &MainView, p: &Palette, cx: &mut Context<MainView>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .flex_none()
                .text_color(p.secondary_label)
                .child("Format"),
        )
        .children(
            view.format_select()
                .map(|select| div().flex_1().min_w_0().child(Select::new(&select.state))),
        )
        .child(
            Button::new("download")
                .primary()
                .label("Download")
                .on_click(cx.listener(|this, _, window, cx| this.download(window, cx))),
        )
        .into_any_element()
}

fn playlist_row(
    view: &MainView,
    entry: &PlaylistEntry,
    i: usize,
    count: usize,
    p: &Palette,
    cx: &mut Context<MainView>,
) -> AnyElement {
    div()
        .id(("entry", i))
        .w_full()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(10.))
        .py(px(5.))
        .when(i + 1 < count, |el| {
            el.border_b_1().border_color(p.separator)
        })
        .hover(|s| s.bg(p.fill))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.form_mut().toggle_entry(i);
            cx.notify();
        }))
        // Accessibility clients press the checkbox itself, never the row.
        .child(
            Checkbox::new(("entry-check", i))
                .checked(view.form().is_selected(i))
                .on_change(cx.listener(move |this, _: &bool, _, cx| {
                    cx.stop_propagation();
                    this.form_mut().toggle_entry(i);
                    cx.notify();
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(entry.title.clone()),
        )
        .when_some(entry.duration, |el, duration| {
            el.child(secondary_text(p).child(format_duration(duration)))
        })
        .into_any_element()
}

fn render_playlist(
    view: &MainView,
    entries: &[PlaylistEntry],
    p: &Palette,
    cx: &mut Context<MainView>,
) -> AnyElement {
    let form = view.form();
    let count = entries.len();
    // Playlists run to a thousand entries; only the rows in view are built.
    let rows = uniform_list(
        "playlist",
        count,
        cx.processor(move |this, range: Range<usize>, _, cx| {
            let p = Palette::global(cx);
            let view = &*this;
            let Some(entries) = view.form().playlist_entries() else {
                return Vec::new();
            };
            range
                .filter_map(|i| Some((i, entries.get(i)?)))
                .map(|(i, entry)| playlist_row(view, entry, i, count, &p, cx))
                .collect()
        }),
    )
    .with_sizing_behavior(ListSizingBehavior::Infer)
    .max_h(px(220.));
    let selected = form.selected_count();

    div()
        .child(
            div()
                .border_1()
                .border_color(p.separator)
                .rounded(px(6.))
                .mb(px(12.))
                .child(rows),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(16.))
                .child(
                    Checkbox::new("select-all")
                        .label("Select All")
                        .checked(form.all_selected())
                        .on_change(cx.listener(|this, _: &bool, _, cx| {
                            this.form_mut().toggle_all();
                            cx.notify();
                        })),
                )
                .child(
                    Checkbox::new("audio-only")
                        .label("Audio Only (MP3)")
                        .checked(form.audio_only())
                        .on_change(cx.listener(|this, checked: &bool, _, cx| {
                            this.form_mut().set_audio_only(*checked);
                            cx.notify();
                        })),
                )
                .child(div().flex_1())
                .child(
                    Button::new("download-playlist")
                        .primary()
                        .label(if selected > 0 {
                            format!("Download ({selected})")
                        } else {
                            "Download".to_owned()
                        })
                        .disabled(selected == 0)
                        .on_click(cx.listener(|this, _, window, cx| this.download(window, cx))),
                ),
        )
        .into_any_element()
}
