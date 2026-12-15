use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled,
    WindowControlArea, div, px,
};
use gpui_component::spinner::Spinner;
use yt_dlp_core::types::{DependencyStatus, ToolInfo};

use super::selectable_text::selectable_text;
use super::style::{group_box, icon, secondary_text};
use super::theme::Palette;
use crate::APP_NAME;
use crate::assets::Icon;

fn centered(p: &Palette) -> gpui::Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .px(px(32.))
        .text_color(p.label)
        .window_control_area(WindowControlArea::Drag)
}

pub fn starting(p: &Palette) -> AnyElement {
    centered(p)
        .flex_row()
        .gap(px(8.))
        .text_color(p.secondary_label)
        .child(Spinner::new())
        .child("Starting…")
        .into_any_element()
}

pub fn couldnt_start(p: &Palette, error: &str) -> AnyElement {
    centered(p)
        .child(icon(Icon::WarningFill, 44., p.orange))
        .child(title("Couldn’t Start"))
        .child(
            div()
                .max_w(px(420.))
                .text_color(p.secondary_label)
                .child(selectable_text("start-error", error)),
        )
        .into_any_element()
}

pub fn missing_tools(p: &Palette, deps: &DependencyStatus) -> AnyElement {
    let commands: Vec<&str> = [
        deps.ytdlp.is_none().then_some("brew install yt-dlp"),
        deps.ffmpeg.is_none().then_some("brew install ffmpeg"),
    ]
    .into_iter()
    .flatten()
    .collect();

    centered(p)
        .child(icon(Icon::WarningFill, 44., p.orange))
        .child(title("Required Tools Are Missing"))
        .child(
            div()
                .max_w(px(420.))
                .text_center()
                .text_color(p.secondary_label)
                .child(format!(
                    "{APP_NAME} needs these command-line tools. Install them with Homebrew, \
                     then quit and reopen the app."
                )),
        )
        .child(
            group_box(p)
                .w(px(300.))
                .px(px(14.))
                .py(px(10.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(tool_row(p, "yt-dlp", deps.ytdlp.as_ref()))
                .child(tool_row(p, "ffmpeg", deps.ffmpeg.as_ref())),
        )
        .when(!commands.is_empty(), |el| {
            el.child(
                group_box(p)
                    .w(px(300.))
                    .px(px(14.))
                    .py(px(8.))
                    .text_size(px(12.))
                    .font_family("Menlo")
                    .child(selectable_text("install-commands", &commands.join("\n"))),
            )
        })
        .into_any_element()
}

fn title(text: &'static str) -> impl IntoElement {
    div()
        .text_size(px(17.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn tool_row(p: &Palette, label: &'static str, tool: Option<&ToolInfo>) -> impl IntoElement {
    let (glyph, color) = match tool {
        Some(_) => (Icon::CheckCircleFill, p.green),
        None => (Icon::XCircleFill, p.red),
    };
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .child(icon(glyph, 16., color))
        .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(label))
        .child(secondary_text(p).child(tool.map_or("Not Found".to_owned(), |t| t.version.clone())))
}
