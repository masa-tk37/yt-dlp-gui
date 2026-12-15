use std::borrow::Cow;

use gpui::{AssetSource, SharedString};

macro_rules! icons {
    ($($variant:ident => $file:literal),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon {
            $($variant),*
        }

        impl Icon {
            #[must_use]
            pub fn path(self) -> &'static str {
                match self {
                    $(Self::$variant => concat!("phosphor/", $file)),*
                }
            }
        }

        fn embedded(path: &str) -> Option<&'static [u8]> {
            match path {
                $(concat!("phosphor/", $file) => Some(include_bytes!(concat!("../assets/icons/", $file))),)*
                _ => None,
            }
        }
    };
}

icons! {
    ArrowCircleDownFill => "arrow-circle-down-fill.svg",
    Broom => "broom.svg",
    CheckCircleFill => "check-circle-fill.svg",
    ClockFill => "clock-fill.svg",
    FilmStrip => "film-strip.svg",
    Link => "link.svg",
    MinusCircleFill => "minus-circle-fill.svg",
    Playlist => "playlist.svg",
    StopCircle => "stop-circle.svg",
    TrayArrowDown => "tray-arrow-down.svg",
    WarningCircleFill => "warning-circle-fill.svg",
    WarningFill => "warning-fill.svg",
    XCircleFill => "x-circle-fill.svg",
}

/// Our icons first, then the Lucide set gpui-component draws its own controls with.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = embedded(path) {
            return Ok(Some(Cow::Borrowed(bytes)));
        }
        gpui_kit_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        gpui_kit_assets::Assets.list(path)
    }
}
