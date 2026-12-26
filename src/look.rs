//! Colors of the toolbar, from the Windows theme, accent and accessibility settings.

use rust_glass::Color;
use windows::{
    UI::ViewManagement::{UIColorType, UISettings},
    Win32::{
        Graphics::Gdi::{
            COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
            SYS_COLOR_INDEX,
        },
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_ACTION,
                SystemParametersInfoW,
            },
        },
    },
    core::BOOL,
};

/// The themes with a tint, by their setting: whether they are dark, and their bar, resting tabs, lens,
/// panels, ink and secondary ink. Their pages are in page.css and reader.js.
const TINTED: [(&str, bool, [u32; 6]); 5] = [
    (
        "evergreen",
        true,
        [0x11231D, 0x1C332B, 0x294438, 0x172B24, 0xEDF8EF, 0xB1CBBB],
    ),
    (
        "atlantic",
        true,
        [0x102338, 0x1B334A, 0x2C4761, 0x162D43, 0xEDF6FF, 0xAFC7DF],
    ),
    (
        // Called Burgundy. Keeps its first name here, as that is what is saved.
        "merlot",
        true,
        [0x2B171F, 0x40242D, 0x51313B, 0x351F28, 0xFFF0EF, 0xDCBABC],
    ),
    (
        "sandstone",
        false,
        [0xF1E5D6, 0xEADACA, 0xFFF8EF, 0xFAF1E6, 0x32251C, 0x6D5545],
    ),
    (
        "sage",
        false,
        [0xDEEAE3, 0xD3E1DA, 0xF6FCF7, 0xEEF6F0, 0x142D25, 0x435F54],
    ),
];

/// Whether a theme is dark. `None` if that is up to Windows.
pub fn is_dark(theme: &str) -> Option<bool> {
    match theme {
        "light" => Some(false),
        "dark" | "dusk" => Some(true),
        _ => TINTED
            .iter()
            .find(|(id, ..)| *id == theme)
            .map(|(_, dark, _)| *dark),
    }
}

#[derive(Clone, Copy)]
pub struct Look {
    pub dark: bool,
    pub reduce_motion: bool,
    /// Whether menus are made of glass. Off without the transparency effects of Windows.
    pub glass: bool,
    /// How tinted that glass is, from 0 for see-through to 1.
    pub tint: f32,
    pub accent: Color,
    pub base: Color,
    /// Tabs in the background.
    pub tab: Color,
    /// The selected tab and the navigation buttons.
    pub lens: Color,
    pub panel: Color,
    pub ink: Color,
    pub title: Color,
    pub suspended: Color,
    pub disabled: Color,
    pub hover: Color,
    /// For what closes or deletes a lot.
    pub danger: Color,
    /// The lit edge of a surface, at full strength.
    pub rim: Color,
}

impl Look {
    // The opaque colors of the design: a page is a separate window, so there is no sample of it to
    // blur below a translucent toolbar. Menus use a picture of it, see `Toolbar::behind`.
    pub fn new(dark: bool, accent: Color) -> Self {
        let ink = Color::hex(if dark { 0xF3F5F7 } else { 0x16191D });
        let pick = |d, l| Color::hex(if dark { d } else { l });
        Self {
            dark,
            reduce_motion: false,
            glass: true,
            tint: 0.5,
            accent,
            base: pick(0x171A1D, 0xF5F7F9),
            tab: pick(0x22262A, 0xE9EDF0),
            lens: pick(0x2C3136, 0xFFFFFF),
            panel: pick(0x1C2025, 0xFAFBFC),
            ink,
            title: pick(0xD9DDE1, 0x343A41),
            suspended: pick(0xA6ADB6, 0x5D646D),
            disabled: ink.alpha(0.38),
            hover: if dark {
                Color::white(0.06)
            } else {
                Color::black(0.05)
            },
            // As on the browser's own pages.
            danger: pick(0xFFB4AB, 0xB3261E),
            rim: if dark { Color::WHITE } else { ink },
        }
    }

    /// The dark look with warm neutral colors, each about as bright as the one it replaces.
    pub fn dusk(accent: Color) -> Self {
        let ink = Color::hex(0xFAF5EE);
        Self {
            base: Color::hex(0x1D1916),
            tab: Color::hex(0x2A2521),
            lens: Color::hex(0x373029),
            panel: Color::hex(0x241F1B),
            ink,
            title: Color::hex(0xE3DCD3),
            suspended: Color::hex(0xB5ABA0),
            disabled: ink.alpha(0.38),
            ..Self::new(true, accent)
        }
    }

    /// The dark or light look in the colors of `theme`, if that is a tinted one.
    fn tinted(theme: &str, accent: Color) -> Option<Self> {
        let (_, dark, colors) = TINTED.iter().find(|(id, ..)| *id == theme)?;
        let [base, tab, lens, panel, ink, quiet] = colors.map(Color::hex);
        Some(Self {
            base,
            tab,
            lens,
            panel,
            ink,
            title: ink.lerp(quiet, 0.4),
            suspended: quiet,
            disabled: ink.alpha(0.38),
            ..Self::new(*dark, accent)
        })
    }

    /// `theme` is a value of that setting.
    pub fn from_system(theme: &str, reduce_motion: bool) -> Self {
        let color = |settings: &UISettings, kind| {
            let c = settings.GetColorValue(kind).ok()?;
            Some(Color::rgb(
                c.R as f32 / 255.0,
                c.G as f32 / 255.0,
                c.B as f32 / 255.0,
            ))
        };
        let settings = UISettings::new().ok();
        let get = |kind| settings.as_ref().and_then(|s| color(s, kind));
        let dark = is_dark(theme)
            .unwrap_or_else(|| get(UIColorType::Background).is_some_and(|c| c.luma() < 0.5));
        // The shades Windows itself uses, which stand out from either theme.
        let accent = get(if dark {
            UIColorType::AccentLight2
        } else {
            UIColorType::AccentDark1
        });
        let accent = accent.unwrap_or(Color::BLUE);
        let mut look = match theme {
            "dusk" => Self::dusk(accent),
            _ => Self::tinted(theme, accent).unwrap_or_else(|| Self::new(dark, accent)),
        };
        look.glass = settings.is_none_or(|s| s.AdvancedEffectsEnabled().unwrap_or(true));
        let mut animations = BOOL(1);
        parameter(SPI_GETCLIENTAREAANIMATION, 0, &mut animations);
        look.reduce_motion = reduce_motion || !animations.as_bool();

        let size = size_of::<HIGHCONTRASTW>() as u32;
        let mut contrast = HIGHCONTRASTW {
            cbSize: size,
            ..Default::default()
        };
        parameter(SPI_GETHIGHCONTRAST, size, &mut contrast);
        if contrast.dwFlags.contains(HCF_HIGHCONTRASTON) {
            let [paper, ink, highlight, gray] = [
                COLOR_WINDOW,
                COLOR_WINDOWTEXT,
                COLOR_HIGHLIGHT,
                COLOR_GRAYTEXT,
            ]
            .map(system_color);
            look = Self {
                dark: paper.luma() < 0.5,
                reduce_motion: look.reduce_motion,
                glass: false,
                tint: 0.5,
                accent: highlight,
                base: paper,
                tab: paper,
                lens: paper,
                panel: paper,
                ink,
                title: ink,
                suspended: ink,
                disabled: gray,
                hover: highlight.alpha(0.3),
                danger: ink,
                rim: ink,
            };
        }
        look
    }

    /// For less important text in menus. Stands out more the more shines through their glass.
    pub fn quiet(&self) -> Color {
        let clear = if self.glass { 1.0 - self.tint } else { 0.0 };
        self.suspended.lerp(self.ink, 0.6 * clear)
    }

    /// Whether surfaces only differ by their outline, as in the Windows contrast themes.
    pub fn outlined(&self) -> bool {
        self.tab == self.base
    }
}

fn parameter<T>(action: SYSTEM_PARAMETERS_INFO_ACTION, size: u32, value: &mut T) {
    // On failure the value stays as it was, which is the usual setting.
    let _ = unsafe {
        SystemParametersInfoW(
            action,
            size,
            Some((value as *mut T).cast()),
            Default::default(),
        )
    };
}

fn system_color(index: SYS_COLOR_INDEX) -> Color {
    let c = unsafe { GetSysColor(index) };
    // Windows stores blue, green, red.
    Color::hex((c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color, b: Color) -> f32 {
        let light = |c: Color| {
            let [r, g, b] = [c.r, c.g, c.b].map(|v| match v {
                v if v <= 0.04045 => v / 12.92,
                v => ((v + 0.055) / 1.055).powf(2.4),
            });
            0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
        };
        let (a, b) = (light(a), light(b));
        a.max(b) / a.min(b)
    }

    #[test]
    fn tinted_themes_are_the_same_everywhere() {
        for (id, dark, [bar, _, lens, panel, ink, quiet]) in TINTED {
            assert_eq!(crate::settings::check("theme", id).as_deref(), Some(id));
            assert_eq!(is_dark(id), Some(dark));
            let colors = format!(
                "--paper: #{bar:06x}; --ink: #{ink:06x}; --quiet: #{quiet:06x}; --fill: #{lens:06x};"
            );
            let page = format!("[data-theme={id}] {{ {colors} --panel: #{panel:06x};");
            assert!(include_str!("pages/page.css").contains(&page), "{page}");
            let reader = format!(":host([data-theme={id}]) dialog {{ {colors}");
            assert!(
                include_str!("pages/reader.js").contains(&reader),
                "{reader}"
            );
            let choice = format!(r#"<option value="{id}">"#);
            let choices = include_str!("pages/settings.html");
            assert_eq!(choices.matches(&choice).count(), 1, "{choice}");
        }
        assert_eq!(is_dark("system"), None);
    }

    #[test]
    fn themes_are_readable() {
        let accent = Color::BLUE;
        let mut looks = vec![
            Look::new(false, accent),
            Look::new(true, accent),
            Look::dusk(accent),
        ];
        looks.extend(TINTED.map(|(id, ..)| Look::tinted(id, accent).unwrap()));
        for look in looks {
            for back in [look.base, look.tab, look.lens, look.panel] {
                // What the mouse is on.
                let hover = back.lerp(look.hover.alpha(1.0), look.hover.a);
                for ink in [look.ink, look.title, look.suspended] {
                    let got = contrast(ink, hover);
                    assert!(got >= 4.5, "{ink:?} on {hover:?}: {got}");
                }
            }
            // Only in menus.
            let hover = look.panel.lerp(look.hover.alpha(1.0), look.hover.a);
            assert!(contrast(look.danger, hover) >= 4.5);
        }
    }

    /// The colors of page.css, on the brightest and darkest of each surface.
    #[test]
    fn home_is_readable() {
        let quiet = |theme| match theme {
            "dark" => 0xADB5BF,
            "light" => 0x565F68,
            "dusk" => 0xBFB3A7,
            _ => TINTED.iter().find(|(id, ..)| *id == theme).unwrap().2[5],
        };
        for (theme, back) in [
            ("dark", [0x0A0B10, 0x101623, 0x1B1D28]),
            ("light", [0xF7F9FB, 0xF7F9FB, 0xE9EDF3]),
            ("dusk", [0x12100F, 0x211C18, 0x30251F]),
            ("evergreen", [0x081612, 0x112D24, 0x1D4033]),
            ("atlantic", [0x081421, 0x142D49, 0x21445E]),
            ("merlot", [0x1B0E14, 0x361822, 0x512833]),
            ("sandstone", [0xF6EEE1, 0xFBEFD8, 0xE4C9B6]),
            ("sage", [0xEAF0EA, 0xF4F7EC, 0xBBD2C5]),
        ] {
            let look = match theme {
                "dark" => Look::new(true, Color::BLUE),
                "light" => Look::new(false, Color::BLUE),
                "dusk" => Look::dusk(Color::BLUE),
                _ => Look::tinted(theme, Color::BLUE).unwrap(),
            };
            let quiet = Color::hex(quiet(theme));
            let card = look
                .base
                .lerp(look.lens, if look.dark { 0.62 } else { 0.7 });
            let well = if look.dark {
                look.base.lerp(Color::BLACK, 0.32)
            } else {
                look.base.lerp(look.tab, 0.75)
            };
            let good = Color::hex(if look.dark { 0x8BDBB3 } else { 0x28765B });
            // What is right on the background is darker in these themes.
            let bare = if matches!(theme, "sandstone" | "sage") {
                0.1
            } else {
                0.0
            };
            let bare = quiet.lerp(look.ink, bare);
            let mut pairs = vec![(good, card)];
            for back in back.map(Color::hex) {
                pairs.extend([(look.ink, back), (bare, back)]);
            }
            for back in [card, well, look.lens] {
                pairs.extend([(look.ink, back), (quiet, back)]);
            }
            for (ink, back) in pairs {
                let got = contrast(ink, back);
                assert!(got >= 4.5, "{theme}: {ink:?} on {back:?}: {got}");
            }
            // The bars are no text.
            assert!(contrast(good, well) >= 3.0, "{theme}");
        }
    }
}
