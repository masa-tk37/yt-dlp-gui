use gpui::{ElementId, IntoElement};
use gpui_base::SelectableText;

pub fn selectable_text(id: impl Into<ElementId>, text: &str) -> impl IntoElement {
    SelectableText::new(id, text.to_owned())
}
