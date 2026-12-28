mod lane_tape;
mod machined;

use rune::{Color, Cursor, El, Icon, TextStyle, Tx, el, icon, row, text};
use veyance_core::DownloadStatus;

use crate::format::status_tag_label;
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;

pub use lane_tape::segment_lane_tape;
pub use machined::{machined_segment, machined_switch};

pub fn status_colors(status: DownloadStatus, theme: &VeyanceTheme) -> (Color, Color) {
    match status {
        DownloadStatus::Downloading | DownloadStatus::Probing | DownloadStatus::Verifying => {
            (theme.active, theme.accent_soft)
        }
        DownloadStatus::Completed => (theme.completed, theme.completed_soft),
        DownloadStatus::Paused => (theme.paused, theme.paused_soft),
        DownloadStatus::Failed => (theme.failed, theme.failed_soft),
        DownloadStatus::Queued => (theme.queued, theme.queued_soft),
    }
}

pub fn primary_btn(
    key: impl Into<String>,
    label: impl Into<String>,
    glyph: Option<&'static Icon>,
    height: f32,
    theme: &VeyanceTheme,
    on_press: impl Fn(&mut VeyanceApp, &mut Tx) + 'static,
) -> El {
    let mut r = row()
        .key(key.into())
        .h(height)
        .px(12.0)
        .radius(4.0)
        .center()
        .gap(6.0)
        .fill(theme.accent)
        .hover_fill(theme.accent_hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press);
    if !theme.reduced_motion {
        r = r.press_scale(0.985);
    }
    if let Some(ic) = glyph {
        r = r.child(icon(ic, 14.0).color(theme.accent_ink));
    }
    r.child(
        text(label.into())
            .font(TextStyle::new(12.5, 600.0).lh(16.0))
            .color(theme.accent_ink),
    )
}

pub fn plate_btn(
    key: impl Into<String>,
    label: impl Into<String>,
    glyph: Option<&'static Icon>,
    height: f32,
    active: bool,
    theme: &VeyanceTheme,
    on_press: impl Fn(&mut VeyanceApp, &mut Tx) + 'static,
) -> El {
    let bg = if active {
        theme.accent_soft
    } else {
        theme.control_bg
    };
    let border = if active {
        theme.accent_border
    } else {
        theme.border_subtle
    };
    let fg = if active { theme.accent } else { theme.fg };

    let mut r = row()
        .key(key.into())
        .h(height)
        .px(10.0)
        .radius(4.0)
        .center()
        .gap(6.0)
        .fill(bg)
        .hover_fill(if active {
            theme.accent_soft
        } else {
            theme.control_hover
        })
        .border(1.0, border)
        .cursor(Cursor::Pointer)
        .on_press(on_press);
    if !theme.reduced_motion {
        r = r.press_scale(0.985);
    }
    if let Some(ic) = glyph {
        r = r.child(icon(ic, 13.5).color(fg));
    }
    r.child(
        text(label.into())
            .font(TextStyle::new(12.0, 500.0).lh(15.0))
            .color(fg),
    )
}

pub fn danger_btn(
    key: impl Into<String>,
    label: impl Into<String>,
    height: f32,
    theme: &VeyanceTheme,
    on_press: impl Fn(&mut VeyanceApp, &mut Tx) + 'static,
) -> El {
    let mut r = row()
        .key(key.into())
        .h(height)
        .px(10.0)
        .radius(4.0)
        .center()
        .fill(theme.failed_soft)
        .hover_fill(theme.failed.alpha(0.24))
        .border(1.0, theme.failed.alpha(0.45))
        .cursor(Cursor::Pointer)
        .on_press(on_press);
    if !theme.reduced_motion {
        r = r.press_scale(0.985);
    }
    r.child(
        text(label.into())
            .font(TextStyle::new(12.0, 600.0).lh(15.0))
            .color(theme.failed),
    )
}

pub fn ghost_icon_btn(
    key: impl Into<String>,
    glyph: &'static Icon,
    help: &'static str,
    active: bool,
    danger: bool,
    theme: &VeyanceTheme,
    on_press: impl Fn(&mut VeyanceApp, &mut Tx) + 'static,
) -> El {
    let fg = if danger {
        theme.failed
    } else if active {
        theme.accent
    } else {
        theme.fg_muted
    };
    let bg = if active {
        theme.accent_soft
    } else {
        Color::TRANSPARENT
    };
    let hover = if danger {
        theme.failed_soft
    } else if active {
        theme.accent_soft
    } else {
        theme.control_bg
    };

    let mut btn = el()
        .key(key.into())
        .size(28.0, 28.0)
        .radius(4.0)
        .center()
        .fill(bg)
        .hover_fill(hover)
        .cursor(Cursor::Pointer)
        .help(help)
        .on_press(on_press);
    if !theme.reduced_motion {
        btn = btn.press_scale(0.96);
    }
    btn.child(icon(glyph, 15.0).color(fg))
}

pub fn status_tag(status: DownloadStatus, theme: &VeyanceTheme) -> El {
    let (fg, bg) = status_colors(status, theme);
    row().center().px(6.0).py(2.0).radius(3.0).fill(bg).child(
        text(status_tag_label(status))
            .font(TextStyle::new(11.0, 500.0).lh(14.0))
            .color(fg),
    )
}

pub fn spec_chip(label: impl Into<String>, fg: Color, bg: Color) -> El {
    row().center().px(6.0).py(2.0).radius(3.0).fill(bg).child(
        text(label.into())
            .font(TextStyle::new(11.0, 500.0).lh(14.0))
            .font_features([(*b"tnum", 1)])
            .color(fg),
    )
}
