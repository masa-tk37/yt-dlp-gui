use gpui::{App, Global, Hsla, WindowAppearance, hsla, px, rgb};
use gpui_component::{Theme, ThemeMode};

use crate::platform::accent_color;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub window_bg: Hsla,
    pub content_bg: Hsla,
    pub label: Hsla,
    pub secondary_label: Hsla,
    pub tertiary_label: Hsla,
    pub separator: Hsla,
    pub fill: Hsla,
    pub fill_strong: Hsla,
    pub accent: Hsla,
    pub green: Hsla,
    pub red: Hsla,
    pub orange: Hsla,
    pub gray: Hsla,
    pub glass_bg: Hsla,
}

impl Global for Palette {}

fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

fn with_alpha(hex: u32, alpha: f32) -> Hsla {
    Hsla {
        a: alpha,
        ..color(hex)
    }
}

impl Palette {
    fn light() -> Self {
        Self {
            window_bg: color(0xf5_f5_f7),
            content_bg: color(0xff_ff_ff),
            label: with_alpha(0, 0.85),
            secondary_label: with_alpha(0, 0.5),
            tertiary_label: with_alpha(0, 0.26),
            separator: with_alpha(0, 0.1),
            fill: with_alpha(0, 0.05),
            fill_strong: with_alpha(0, 0.09),
            accent: color(0x00_7a_ff),
            green: color(0x28_cd_41),
            red: color(0xff_3b_30),
            orange: color(0xff_95_00),
            gray: color(0x8e_8e_93),
            glass_bg: with_alpha(0xfa_fa_fc, 0.92),
        }
    }

    fn dark() -> Self {
        Self {
            window_bg: color(0x1c_1c_1e),
            content_bg: color(0x2c_2c_2e),
            label: with_alpha(0xff_ff_ff, 0.85),
            secondary_label: with_alpha(0xff_ff_ff, 0.55),
            tertiary_label: with_alpha(0xff_ff_ff, 0.25),
            separator: with_alpha(0xff_ff_ff, 0.1),
            fill: with_alpha(0xff_ff_ff, 0.08),
            fill_strong: with_alpha(0xff_ff_ff, 0.13),
            accent: color(0x0a_84_ff),
            green: color(0x32_d7_4b),
            red: color(0xff_45_3a),
            orange: color(0xff_9f_0a),
            gray: color(0x98_98_9d),
            glass_bg: with_alpha(0x2c_2c_2e, 0.9),
        }
    }

    #[must_use]
    pub fn global(cx: &App) -> Self {
        *cx.global::<Self>()
    }
}

fn lighten(c: Hsla, amount: f32) -> Hsla {
    Hsla {
        l: (c.l + amount).clamp(0.0, 1.0),
        ..c
    }
}

pub fn sync(cx: &mut App) {
    let dark = matches!(
        cx.window_appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    );
    let mut palette = if dark {
        Palette::dark()
    } else {
        Palette::light()
    };
    if let Some(accent) = accent_color::current() {
        palette.accent = accent.into();
    }
    if cx.try_global::<Palette>() == Some(&palette) {
        return;
    }
    let mode = if dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    // A mode switch reloads gpui-component's stock colors, so ours go on in a second update.
    Theme::change(mode, None, cx);
    Theme::update(cx, |theme| apply(theme, &palette));
    cx.set_global(palette);
}

fn apply(theme: &mut Theme, p: &Palette) {
    let white = hsla(0., 0., 1., 1.);
    let transparent = hsla(0., 0., 0., 0.);
    theme.font_size = px(13.);
    theme.radius = px(6.);
    theme.radius_lg = px(10.);

    let c = &mut theme.colors;
    c.background = p.window_bg;
    c.foreground = p.label;
    c.border = p.separator;
    c.input = p.separator;
    c.ring = p.accent.opacity(0.5);
    c.caret = p.label;
    c.selection = p.accent.opacity(0.3);
    c.muted = p.fill;
    c.muted_foreground = p.secondary_label;
    c.accent = p.fill_strong;
    c.accent_foreground = p.label;
    c.popover = p.content_bg;
    c.popover_foreground = p.label;
    c.group_box = p.content_bg;
    c.group_box_foreground = p.label;
    c.window_border = p.separator;
    c.title_bar = p.glass_bg;
    c.title_bar_border = p.separator;
    c.overlay = transparent;

    c.primary = p.accent;
    c.primary_hover = lighten(p.accent, 0.06);
    c.primary_active = lighten(p.accent, -0.06);
    c.primary_foreground = white;
    c.button_primary = c.primary;
    c.button_primary_hover = c.primary_hover;
    c.button_primary_active = c.primary_active;
    c.button_primary_foreground = white;

    c.secondary = p.fill;
    c.secondary_hover = p.fill_strong;
    c.secondary_active = p.fill_strong;
    c.secondary_foreground = p.label;
    c.button = p.fill;
    c.button_hover = p.fill_strong;
    c.button_active = p.fill_strong;
    c.button_foreground = p.label;

    c.list = transparent;
    c.list_even = transparent;
    c.list_hover = p.fill;
    c.list_active = p.accent.opacity(0.2);
    c.list_active_border = p.accent;
    c.progress_bar = p.accent;
    c.switch = p.accent;
    c.link = p.accent;
    c.danger = p.red;
    c.success = p.green;
    c.warning = p.orange;
    c.scrollbar = transparent;
    c.scrollbar_thumb = p.tertiary_label;
    c.scrollbar_thumb_hover = p.secondary_label;
}
