use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use gpui_component::tooltip::Tooltip;

use super::theme::Palette;
use crate::assets::Icon;

pub const TOOLBAR_HEIGHT: f32 = 52.;
/// The traffic lights sit at x=20 and span about 52 pt.
pub const TOOLBAR_LEADING_INSET: f32 = 88.;

pub fn icon(icon: Icon, size: f32, color: gpui::Hsla) -> impl IntoElement {
    svg()
        .path(icon.path())
        .size(px(size))
        .flex_none()
        .text_color(color)
}

pub fn group_box(p: &Palette) -> Div {
    div()
        .bg(p.content_bg)
        .rounded(px(10.))
        .border_1()
        .border_color(p.separator)
}

pub fn group_heading(p: &Palette, title: &'static str) -> impl IntoElement {
    div()
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.label)
        .mx(px(4.))
        .mb(px(6.))
        .child(title)
}

pub fn row_divider(p: &Palette) -> impl IntoElement {
    div().h(px(1.)).ml(px(14.)).bg(p.separator)
}

pub fn secondary_text(p: &Palette) -> Div {
    div().text_size(px(11.)).text_color(p.secondary_label)
}

pub fn icon_button(
    id: impl Into<ElementId>,
    glyph: Icon,
    tooltip: &'static str,
    enabled: bool,
    p: &Palette,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let button = div()
        .id(id)
        .size(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .child(icon(glyph, 18., p.label))
        .tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx));
    if !enabled {
        return button.opacity(0.35).into_any_element();
    }
    let hover = p.fill_strong;
    button
        .hover(move |s| s.bg(hover))
        .on_click(on_click)
        .into_any_element()
}
