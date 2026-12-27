use super::{ACC, BG, INK, LINE, SOFT, SUB};
use gpui::{Rgba, WindowAppearance, rgb};
use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Debug, Default, Copy, Clone, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Light,
    Dark,
    System,
}

impl Mode {
    pub fn dark(self, appearance: WindowAppearance) -> bool {
        self == Self::Dark
            || (self == Self::System
                && matches!(
                    appearance,
                    WindowAppearance::Dark | WindowAppearance::VibrantDark
                ))
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Palette {
    pub sidebar: u32,
    pub canvas: u32,
    pub surface: u32,
    pub line: u32,
    pub accent: u32,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            sidebar: 0xf3ecdb,
            canvas: 0xfaf5e8,
            surface: 0xfffdf8,
            line: 0xe6dbc4,
            accent: 0x214875,
        }
    }
}

impl Palette {
    pub const PRESETS: [(&'static str, Self); 5] = [
        (
            "暖黄羊皮",
            Self {
                sidebar: 0xf3ecdb,
                canvas: 0xfaf5e8,
                surface: 0xfffdf8,
                line: 0xe6dbc4,
                accent: 0x214875,
            },
        ),
        (
            "奶油米纸",
            Self {
                sidebar: 0xf4e9ce,
                canvas: 0xfcf5e1,
                surface: 0xfffdf6,
                line: 0xe7d6b3,
                accent: 0x1f456e,
            },
        ),
        (
            "暖杏书页",
            Self {
                sidebar: 0xf5eadb,
                canvas: 0xfdf6ec,
                surface: 0xfffdfa,
                line: 0xe9d8c2,
                accent: 0x2b4c7e,
            },
        ),
        (
            "素雅宣纸",
            Self {
                sidebar: 0xefece4,
                canvas: 0xf8f6f0,
                surface: 0xffffff,
                line: 0xe4dfd3,
                accent: 0x234b7a,
            },
        ),
        (
            "莫兰迪墨绿",
            Self {
                sidebar: 0xf2ecdd,
                canvas: 0xfaf6eb,
                surface: 0xfffdf8,
                line: 0xe4dac4,
                accent: 0x275a47,
            },
        ),
    ];
}

pub fn nudge(hex: u32, dr: i16, dg: i16, db: i16) -> u32 {
    let r = (((hex >> 16) & 0xff) as i16 + dr).clamp(0, 255) as u32;
    let g = (((hex >> 8) & 0xff) as i16 + dg).clamp(0, 255) as u32;
    let b = ((hex & 0xff) as i16 + db).clamp(0, 255) as u32;
    (r << 16) | (g << 8) | b
}

pub fn format_hex(hex: u32) -> String {
    format!("#{:06X}", hex & 0xffffff)
}

pub fn parse_hex(input: &str) -> Option<u32> {
    let s = input.trim().trim_start_matches('#');
    if s.len() != 6 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(s, 16).ok()
}

// One GPUI window per process. Set before rendering the root and its input children.
// Rasterized PDF content never goes through this palette.
thread_local! {static DARK:Cell<bool>=const{Cell::new(false)};}
pub const DEFAULT_FONT: u8 = 14;
pub const FONT_RANGE: std::ops::RangeInclusive<u8> = 12..=18;
thread_local! {static FONT:Cell<u8>=const{Cell::new(DEFAULT_FONT)};}
thread_local! {static PALETTE:Cell<Palette>=Cell::new(Palette::default());}

pub fn font(offset: f32) -> gpui::Pixels {
    gpui::px((FONT.get() as f32 + offset).max(11.))
}

pub fn list_height(density: usize) -> gpui::Pixels {
    let base = match density {
        1 => 94.,
        2 => 122.,
        _ => 108.,
    };
    gpui::px(base + (FONT.get() as f32 - DEFAULT_FONT as f32) * 5.)
}

pub fn select(mode: Mode, appearance: WindowAppearance, font: Option<u8>) {
    FONT.set(
        font.filter(|n| FONT_RANGE.contains(n))
            .unwrap_or(DEFAULT_FONT),
    );
    DARK.set(mode.dark(appearance))
}

pub fn set_palette(palette: Palette) {
    PALETTE.set(palette);
}

/// Tier 3: Floating warm ivory-cream paper card surface
pub fn surface() -> Rgba {
    if DARK.get() {
        rgb(0x202630)
    } else {
        rgb(PALETTE.get().surface)
    }
}

/// Crisp white pill / active segmented thumb & active nav pill
pub fn pill_active() -> Rgba {
    if DARK.get() {
        rgb(0x2b3340)
    } else {
        rgb(0xffffff)
    }
}

/// Tier 1: Warm cream-parchment sidebar & top tab bar
pub fn sidebar_bg() -> Rgba {
    if DARK.get() {
        rgb(0x13161b)
    } else {
        rgb(PALETTE.get().sidebar)
    }
}

/// Tier 2: Warm cream-yellow parchment canvas behind floating cards
pub fn canvas_bg() -> Rgba {
    if DARK.get() {
        rgb(0x181c22)
    } else {
        rgb(PALETTE.get().canvas)
    }
}

/// Recessed warm-sand track for segmented controls
pub fn track_bg() -> Rgba {
    if DARK.get() {
        rgb(0x13161b)
    } else {
        rgb(nudge(PALETTE.get().sidebar, -8, -10, -14))
    }
}

/// Soft-filled warm-cream toolbar button background
pub fn tool_bg() -> Rgba {
    if DARK.get() {
        rgb(0x252c37)
    } else {
        rgb(nudge(PALETTE.get().sidebar, -4, -5, -8))
    }
}

/// Hover background for soft-filled toolbar button
pub fn tool_hover_bg() -> Rgba {
    if DARK.get() {
        rgb(0x2f3846)
    } else {
        rgb(nudge(PALETTE.get().sidebar, -14, -19, -29))
    }
}

/// Hover background for paper cards & subtle list items
pub fn row_hover_bg() -> Rgba {
    if DARK.get() {
        rgb(0x262d39)
    } else {
        rgb(nudge(PALETTE.get().canvas, 1, 1, 0))
    }
}

/// Deep scholarly accent for primary buttons & selected paper cards
pub fn navy() -> Rgba {
    rgb(PALETTE.get().accent)
}

/// Darker accent on primary button hover
pub fn navy_hover() -> Rgba {
    rgb(nudge(PALETTE.get().accent, -10, -14, -22))
}

/// Gold star accent (#F5A623)
pub fn star_gold() -> Rgba {
    rgb(0xf5a623)
}

/// Warm desk backdrop around PDF pages
pub fn desk_bg() -> Rgba {
    if DARK.get() {
        rgb(0x13161b)
    } else {
        rgb(nudge(PALETTE.get().sidebar, -9, -12, -17))
    }
}

/// Active quick-filter chip colors: (background, foreground, border)
pub fn filter_chip_active() -> (Rgba, Rgba, Rgba) {
    if DARK.get() {
        (rgb(0x1c3a2c), rgb(0x7be0b2), rgb(0x2e5e47))
    } else {
        (rgb(0xe4f1e8), rgb(0x1f6444), rgb(0xb3d4be))
    }
}

/// Neutral metadata badge colors on paper cards: (background, foreground, border)
pub fn meta_pill(on_navy: bool) -> (Rgba, Rgba, Rgba) {
    if on_navy {
        return (rgb(0xedf2f8), rgb(0x243b55), rgb(0xd7e2ee));
    }
    if DARK.get() {
        (rgb(0x272e3a), rgb(0xb9c3d2), rgb(0x343d4d))
    } else {
        let p = PALETTE.get();
        (rgb(nudge(p.canvas, -6, -7, -8)), rgb(0x5b5243), rgb(p.line))
    }
}

/// Semantic status capsule colors: (background, foreground)
pub fn status_pill(status: &str, on_navy: bool) -> (Rgba, Rgba) {
    if on_navy {
        return match status {
            "read" => (rgb(0xe2f4ea), rgb(0x166440)),
            "unread" => (rgb(0xf3efe3), rgb(0x52493c)),
            _ => (rgb(0xfdebd0), rgb(0x924c07)),
        };
    }
    if DARK.get() {
        match status {
            "read" => (rgb(0x19372a), rgb(0x6ed4a5)),
            "unread" => (rgb(0x2a313c), rgb(0xb8c1cf)),
            _ => (rgb(0x3f2d16), rgb(0xf5bc67)),
        }
    } else {
        match status {
            "read" => (rgb(0xdff3e8), rgb(0x176944)),
            "unread" => (rgb(nudge(PALETTE.get().sidebar, -3, -3, -4)), rgb(0x635846)),
            _ => (rgb(0xfdecd2), rgb(0x9a5208)),
        }
    }
}

/// Soft gold ranking badge colors: (background, foreground, border)
pub fn rank_pill(on_navy: bool) -> (Rgba, Rgba, Rgba) {
    if on_navy {
        return (rgb(0xfbf1d6), rgb(0x7c550e), rgb(0xe8d29b));
    }
    if DARK.get() {
        (rgb(0x382e18), rgb(0xe9c46a), rgb(0x524322))
    } else {
        (rgb(0xfbf1d6), rgb(0x7e570e), rgb(0xe8d29b))
    }
}

/// Subtle count pill colors for left navigation
pub fn nav_count_pill(active: bool) -> (Rgba, Rgba) {
    let p = PALETTE.get();
    if active {
        if DARK.get() {
            (rgb(p.accent), rgb(0xf2f6fb))
        } else {
            (rgb(p.accent), rgb(0xffffff))
        }
    } else if DARK.get() {
        (rgb(0x202630), rgb(0x929cac))
    } else {
        (rgb(nudge(p.sidebar, -12, -14, -17)), rgb(0x6b604e))
    }
}

pub fn color(value: u32) -> Rgba {
    let p = PALETTE.get();
    if !DARK.get() {
        // Map core semantic tokens & harmonize legacy cool-blue hex literals to active Palette
        return rgb(match value {
            ACC => p.accent,
            BG => p.canvas,
            LINE => p.line,
            SOFT => nudge(p.sidebar, -6, -8, -10),
            0xf1f4f9 | 0xefece6 | 0xf3ecdb => p.sidebar,
            0xfcfbf8 | 0xfffdf8 => p.surface,
            0xf1f6ff => nudge(p.canvas, -6, -6, -6),
            0xe6ecf5 => nudge(p.sidebar, -8, -10, -14),
            0xdde5f0 | 0xdfe7f2 => nudge(p.line, -4, -4, -6),
            0xdce9ff => nudge(p.sidebar, -12, -12, -12),
            0xe4e9f0 | 0xe6e2d9 => nudge(p.sidebar, -9, -12, -17),
            0x485c75 => 0x625849,
            0xbecbdd => nudge(p.line, -20, -22, -26),
            0x98baf2 => nudge(p.accent, 65, 65, 65),
            other => other,
        });
    }
    rgb(match value {
        INK => 0xe8e6e1,
        SUB => 0x9aa3b2,
        ACC => 0x78a6dc,
        LINE => 0x2c3340,
        BG => 0x181c22,
        SOFT => 0x223247,
        0xffffff | 0xfcfbf8 | 0xfffdf8 => 0x202630,
        0xf1f4f9 | 0xefece6 | 0xf3ecdb => 0x13161b,
        0x485c75 => 0xb7c0ce,
        0xf1f6ff | 0xe6ecf5 | 0xebe2cd => 0x273242,
        0xdde5f0 | 0xdfe7f2 | 0xdce9ff => 0x313d4f,
        0xe4e9f0 | 0xe6e2d9 | 0xeae0ca => 0x13161b,
        0xbecbdd => 0x4b5566,
        0x98baf2 => 0x567ba6,
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::{Mode, Palette, WindowAppearance::*, color, parse_hex, select, set_palette, surface};
    use gpui::rgb;

    #[test]
    fn respects_system_only_when_selected() {
        assert!(Mode::System.dark(Dark));
        assert!(Mode::System.dark(VibrantDark));
        assert!(!Mode::System.dark(Light));
        assert!(!Mode::Light.dark(Dark));
        assert!(Mode::Dark.dark(Light));
    }

    #[test]
    fn dark_three_tier_warm_graphite_elevation() {
        set_palette(Palette::default());
        select(Mode::Dark, Light, None);
        assert_eq!(super::sidebar_bg(), rgb(0x13161b));
        assert_eq!(super::canvas_bg(), rgb(0x181c22));
        assert_eq!(surface(), rgb(0x202630));
        assert_eq!(color(0xffffff), rgb(0x202630));
        select(Mode::Light, Light, None);
        assert_eq!(super::sidebar_bg(), rgb(0xf3ecdb));
        assert_eq!(super::canvas_bg(), rgb(0xfaf5e8));
        assert_eq!(surface(), rgb(0xfffdf8));
        assert_eq!(parse_hex("#F7EED6"), Some(0xf7eed6));
        assert_eq!(parse_hex("bad"), None);
    }
}
