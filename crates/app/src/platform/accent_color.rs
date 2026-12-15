use gpui::Rgba;

#[cfg(target_os = "macos")]
#[must_use]
pub fn current() -> Option<Rgba> {
    use objc2_app_kit::{NSColor, NSColorSpace};

    let color =
        NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "color components are in 0.0..=1.0"
    )]
    let channel = |v: f64| v.clamp(0.0, 1.0) as f32;
    Some(Rgba {
        r: channel(color.redComponent()),
        g: channel(color.greenComponent()),
        b: channel(color.blueComponent()),
        a: 1.0,
    })
}

#[cfg(not(target_os = "macos"))]
#[must_use]
pub fn current() -> Option<Rgba> {
    None
}
