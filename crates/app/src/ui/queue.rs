use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, div,
    px,
};
use gpui_component::progress::Progress;
use yt_dlp_core::types::JobStatus;

use super::main_view::MainView;
use super::model::downloads::{Downloads, JobRow, detail_text};
use super::selectable_text::selectable_text;
use super::style::{group_box, group_heading, icon, icon_button, secondary_text};
use super::theme::Palette;
use crate::assets::Icon;

fn status_icon(status: &JobStatus, p: &Palette) -> (Icon, gpui::Hsla) {
    match status {
        JobStatus::Pending => (Icon::ClockFill, p.gray),
        JobStatus::Downloading => (Icon::ArrowCircleDownFill, p.accent),
        JobStatus::Completed => (Icon::CheckCircleFill, p.green),
        JobStatus::Failed => (Icon::WarningCircleFill, p.red),
        JobStatus::Cancelled => (Icon::MinusCircleFill, p.gray),
    }
}

pub fn render(downloads: &Downloads, p: &Palette, cx: &mut Context<MainView>) -> AnyElement {
    let rows = downloads.rows();
    if rows.is_empty() {
        return div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .pb(px(52.))
            .text_color(p.secondary_label)
            .child(icon(Icon::TrayArrowDown, 44., p.tertiary_label))
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.label)
                    .child("No Downloads"),
            )
            .child("Paste a link in the toolbar to get started.")
            .into_any_element();
    }

    let count = rows.len();
    div()
        .child(group_heading(p, "Downloads"))
        .child(
            group_box(p).overflow_hidden().children(
                rows.iter()
                    .enumerate()
                    .map(|(i, row)| render_row(row, i + 1 == count, p, cx)),
            ),
        )
        .into_any_element()
}

fn render_row(row: &JobRow, is_last: bool, p: &Palette, cx: &mut Context<MainView>) -> AnyElement {
    let job = &row.job;
    let (glyph, color) = status_icon(&job.status, p);
    let downloading = job.status == JobStatus::Downloading;
    let cancellable = downloading || job.status == JobStatus::Pending;
    let name = job.title.clone().unwrap_or_else(|| job.url.clone());
    let detail = detail_text(row);

    let progress = downloading.then(|| {
        let bar = Progress::new(("progress", job.seq)).h(px(4.)).my(px(4.));
        match job.progress {
            #[expect(clippy::cast_possible_truncation, reason = "a percentage")]
            Some(value) => bar.value(value as f32),
            None => bar.loading(true),
        }
    });
    let detail = if job.status == JobStatus::Failed {
        secondary_text(p)
            .child(selectable_text(("job-error", job.seq), &detail))
            .into_any_element()
    } else {
        secondary_text(p)
            .truncate()
            .child(detail)
            .into_any_element()
    };

    let hover = p.fill;
    div()
        .id(("job", job.seq))
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(12.))
        .py(px(8.))
        .when(!is_last, |el| el.border_b_1().border_color(p.separator))
        .hover(move |s| s.bg(hover))
        .child(icon(glyph, 22., color))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(name))
                .children(progress)
                .child(detail),
        )
        .when(cancellable, |el| {
            let id = job.id.clone();
            el.child(icon_button(
                ("stop", job.seq),
                Icon::XCircleFill,
                "Stop",
                true,
                p,
                cx.listener(move |this, _, _, cx| this.cancel(&id, cx)),
            ))
        })
        .into_any_element()
}
