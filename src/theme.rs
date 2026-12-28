use rune::{Anim, Color, ColorScheme, Spring, oklch};
use rune_kit::{Kit, PaletteSeed};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::System => system_dark,
            Self::Dark => true,
            Self::Light => false,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::System => 0,
            Self::Dark => 1,
            Self::Light => 2,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Dark,
            2 => Self::Light,
            _ => Self::System,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "dark" => Self::Dark,
            "light" => Self::Light,
            _ => Self::System,
        }
    }

    pub fn color_scheme(self) -> ColorScheme {
        match self {
            Self::System => ColorScheme::System,
            Self::Dark => ColorScheme::Dark,
            Self::Light => ColorScheme::Light,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MotionMode {
    #[default]
    System,
    Reduced,
    Full,
}

impl MotionMode {
    pub fn is_reduced(self, system_reduced: bool) -> bool {
        match self {
            Self::System => system_reduced,
            Self::Reduced => true,
            Self::Full => false,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::System => 0,
            Self::Reduced => 1,
            Self::Full => 2,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Reduced,
            2 => Self::Full,
            _ => Self::System,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Reduced => "reduced",
            Self::Full => "full",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "reduced" => Self::Reduced,
            "full" => Self::Full,
            _ => Self::System,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SidebarMetrics {
    pub pad: f32,
    pub icon: f32,
    pub gap: f32,
    pub row: f32,
    pub radius: f32,
    pub expanded_w: f32,
}

impl SidebarMetrics {
    pub const DEFAULT: Self = Self {
        pad: 8.0,
        icon: 16.0,
        gap: 8.0,
        row: 32.0,
        radius: 4.0,
        expanded_w: 228.0,
    };

    pub const fn inset(self) -> f32 {
        (self.row - self.icon) / 2.0
    }

    pub const fn band(self) -> f32 {
        self.row + 2.0 * self.pad
    }

    pub const fn nudge(self) -> f32 {
        self.icon / 16.0
    }

    pub const fn section_gap(self) -> f32 {
        self.row / 2.0
    }

    pub const fn label_h(self) -> f32 {
        self.row - self.pad
    }

    pub const fn collapsed_w(self) -> f32 {
        self.row + 2.0 * self.pad
    }

    pub const fn width(self, collapsed: bool) -> f32 {
        if collapsed {
            self.collapsed_w()
        } else {
            self.expanded_w
        }
    }
}

pub struct VeyanceTheme {
    pub kit: Kit,
    pub reduced_motion: bool,
    pub system_reduced_motion: bool,
    pub rail_bg: Color,
    pub rail_fg: Color,
    pub rail_fg_muted: Color,
    pub rail_fg_faint: Color,
    pub rail_border: Color,
    pub rail_hover: Color,
    pub rail_selected: Color,
    pub rail_accent: Color,
    pub deck_bg: Color,
    pub plate_bg: Color,
    pub control_bg: Color,
    pub control_hover: Color,
    pub well_bg: Color,
    pub well_fg: Color,
    pub well_fg_muted: Color,
    pub well_accent: Color,
    pub well_track: Color,
    pub fg: Color,
    pub fg_muted: Color,
    pub fg_faint: Color,
    pub titlebar_fg: Color,
    pub border: Color,
    pub border_subtle: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_soft: Color,
    pub accent_border: Color,
    pub accent_ink: Color,
    pub active: Color,
    pub completed: Color,
    pub completed_soft: Color,
    pub paused: Color,
    pub paused_soft: Color,
    pub retrying: Color,
    pub failed: Color,
    pub failed_soft: Color,
    pub queued: Color,
    pub queued_soft: Color,
    pub steel: Color,
    pub steel_soft: Color,
    pub row_selected: Color,
    pub row_hover: Color,
    pub cursor_cap: Color,
}

impl VeyanceTheme {
    pub fn build(dark: bool, reduced_motion: bool, system_reduced_motion: bool) -> Self {
        if dark {
            let rail_bg = oklch(0.135, 0.011, 56.0);
            let deck_bg = oklch(0.168, 0.009, 60.0);
            let plate_bg = oklch(0.194, 0.010, 60.0);
            let well_bg = oklch(0.108, 0.008, 54.0);
            let control_bg = oklch(0.228, 0.011, 62.0);
            let control_hover = oklch(0.262, 0.012, 62.0);
            let fg = oklch(0.948, 0.013, 78.0);
            let fg_muted = oklch(0.685, 0.014, 70.0);
            let fg_faint = oklch(0.535, 0.012, 66.0);
            let border_subtle = oklch(0.275, 0.012, 64.0);
            let border = oklch(0.340, 0.014, 65.0);
            let accent = oklch(0.695, 0.188, 39.0);
            let accent_hover = oklch(0.735, 0.192, 41.0);
            let accent_ink = oklch(0.120, 0.010, 45.0);
            let completed = oklch(0.725, 0.138, 155.0);
            let paused = oklch(0.785, 0.142, 82.0);
            let retrying = oklch(0.740, 0.165, 60.0);
            let failed = oklch(0.645, 0.195, 22.0);
            let queued = oklch(0.640, 0.014, 68.0);
            let steel = oklch(0.710, 0.115, 238.0);
            let mut kit = Kit::from_palette(PaletteSeed {
                bg: deck_bg,
                fg,
                accent,
            });
            if reduced_motion {
                kit.motion.control = Spring::NONE;
                kit.motion.overlay = Spring::NONE;
                kit.motion.disclosure = Spring::NONE;
                kit.motion.hover = Some((Anim::INSTANT, Anim::INSTANT));
                kit.motion.press = Some((Anim::INSTANT, Anim::INSTANT));
            }
            Self {
                kit,
                reduced_motion,
                system_reduced_motion,
                rail_bg,
                rail_fg: fg,
                rail_fg_muted: fg_muted,
                rail_fg_faint: fg_faint,
                rail_border: border_subtle,
                rail_hover: fg.alpha(0.06),
                rail_selected: accent.alpha(0.15),
                rail_accent: accent,
                deck_bg,
                plate_bg,
                control_bg,
                control_hover,
                well_bg,
                well_fg: fg,
                well_fg_muted: fg_muted,
                well_accent: accent,
                well_track: fg.alpha(0.11),
                fg,
                fg_muted,
                fg_faint,
                titlebar_fg: fg,
                border,
                border_subtle,
                accent,
                accent_hover,
                accent_soft: accent.alpha(0.14),
                accent_border: accent.alpha(0.35),
                accent_ink,
                active: accent,
                completed,
                completed_soft: completed.alpha(0.14),
                paused,
                paused_soft: paused.alpha(0.15),
                retrying,
                failed,
                failed_soft: failed.alpha(0.16),
                queued,
                queued_soft: queued.alpha(0.16),
                steel,
                steel_soft: steel.alpha(0.14),
                row_selected: accent.alpha(0.11),
                row_hover: fg.alpha(0.045),
                cursor_cap: oklch(0.965, 0.014, 82.0),
            }
        } else {
            let rail_bg = oklch(0.922, 0.011, 78.0);
            let deck_bg = oklch(0.962, 0.008, 82.0);
            let plate_bg = oklch(0.992, 0.004, 82.0);
            let control_bg = oklch(0.926, 0.010, 78.0);
            let control_hover = oklch(0.892, 0.012, 76.0);
            let well_bg = oklch(0.916, 0.011, 78.0);
            let fg = oklch(0.175, 0.012, 56.0);
            let fg_muted = oklch(0.435, 0.014, 62.0);
            let fg_faint = oklch(0.560, 0.012, 66.0);
            let border_subtle = oklch(0.858, 0.013, 74.0);
            let border = oklch(0.785, 0.015, 72.0);
            let accent = oklch(0.565, 0.205, 36.0);
            let accent_hover = oklch(0.520, 0.208, 35.0);
            let accent_ink = oklch(0.992, 0.004, 82.0);
            let completed = oklch(0.485, 0.145, 155.0);
            let paused = oklch(0.565, 0.148, 76.0);
            let retrying = oklch(0.580, 0.168, 58.0);
            let failed = oklch(0.525, 0.205, 22.0);
            let queued = oklch(0.475, 0.014, 64.0);
            let steel = oklch(0.480, 0.128, 238.0);
            let mut kit = Kit::from_palette(PaletteSeed {
                bg: deck_bg,
                fg,
                accent,
            });
            if reduced_motion {
                kit.motion.control = Spring::NONE;
                kit.motion.overlay = Spring::NONE;
                kit.motion.disclosure = Spring::NONE;
                kit.motion.hover = Some((Anim::INSTANT, Anim::INSTANT));
                kit.motion.press = Some((Anim::INSTANT, Anim::INSTANT));
            }
            Self {
                kit,
                reduced_motion,
                system_reduced_motion,
                rail_bg,
                rail_fg: fg,
                rail_fg_muted: fg_muted,
                rail_fg_faint: fg_faint,
                rail_border: border_subtle,
                rail_hover: fg.alpha(0.055),
                rail_selected: accent.alpha(0.13),
                rail_accent: accent,
                deck_bg,
                plate_bg,
                control_bg,
                control_hover,
                well_bg,
                well_fg: fg,
                well_fg_muted: fg_muted,
                well_accent: accent,
                well_track: oklch(0.842, 0.012, 76.0),
                fg,
                fg_muted,
                fg_faint,
                titlebar_fg: fg,
                border,
                border_subtle,
                accent,
                accent_hover,
                accent_soft: accent.alpha(0.12),
                accent_border: accent.alpha(0.32),
                accent_ink,
                active: accent,
                completed,
                completed_soft: completed.alpha(0.12),
                paused,
                paused_soft: paused.alpha(0.14),
                retrying,
                failed,
                failed_soft: failed.alpha(0.12),
                queued,
                queued_soft: queued.alpha(0.11),
                steel,
                steel_soft: steel.alpha(0.12),
                row_selected: accent.alpha(0.09),
                row_hover: fg.alpha(0.04),
                cursor_cap: oklch(0.200, 0.012, 56.0),
            }
        }
    }
}
