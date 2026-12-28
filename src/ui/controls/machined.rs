use rune::{Color, Cursor, El, Icon, Spring, TextStyle, Tx, el, icon, row, text};

use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;

pub fn machined_switch(
    key: impl Into<String>,
    label: impl Into<String>,
    checked: bool,
    theme: &VeyanceTheme,
    on_toggle: impl Fn(&mut VeyanceApp, &mut Tx) + 'static,
) -> El {
    let track_bg = if checked {
        theme.accent_soft
    } else {
        theme.well_bg
    };
    let track_border = if checked {
        theme.accent_border
    } else {
        theme.border
    };
    let thumb_bg = if checked {
        theme.accent
    } else {
        theme.control_hover
    };
    let grip_color = if checked {
        theme.accent_ink.alpha(0.65)
    } else {
        theme.fg_faint.alpha(0.7)
    };

    let key_str = key.into();
    let thumb = el()
        .key(format!("{key_str}-thumb"))
        .size(16.0, 14.0)
        .radius(2.0)
        .center()
        .fill(thumb_bg)
        .motion(if theme.reduced_motion {
            Spring::NONE
        } else {
            Spring::new(0.16, 0.0)
        })
        .child(el().size(2.0, 6.0).radius(1.0).fill(grip_color));

    let spacer = el().grow(1.0).h_full();

    let mut track = row()
        .key(key_str)
        .size(40.0, 20.0)
        .padding(2.0)
        .radius(3.0)
        .center_y()
        .fill(track_bg)
        .hover_fill(if checked {
            theme.accent.alpha(0.20)
        } else {
            theme.control_bg
        })
        .border(1.0, track_border)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role("switch")
        .label(label.into())
        .on_press(on_toggle);
    if !theme.reduced_motion {
        track = track.press_scale(0.96);
    }

    if checked {
        track = track.child(spacer).child(thumb);
    } else {
        track = track.child(thumb).child(spacer);
    }
    track
}

pub fn machined_segment(
    key_prefix: impl Into<String>,
    items: &[(&'static str, Option<&'static Icon>)],
    selected: Option<usize>,
    theme: &VeyanceTheme,
    on_pick: impl Fn(&mut VeyanceApp, usize, &mut Tx) + Clone + 'static,
) -> El {
    let prefix = key_prefix.into();
    let mut shell = row()
        .key(prefix.clone())
        .h(28.0)
        .padding(2.0)
        .gap(2.0)
        .radius(4.0)
        .center_y()
        .fill(theme.well_bg)
        .border(1.0, theme.border_subtle);

    for (idx, (label, glyph)) in items.iter().enumerate() {
        let is_active = selected == Some(idx);
        let fg = if is_active { theme.fg } else { theme.fg_muted };
        let bg = if is_active {
            theme.plate_bg
        } else {
            Color::TRANSPARENT
        };
        let handler = on_pick.clone();
        let mut cell = row()
            .key(format!("{prefix}-{idx}"))
            .h(22.0)
            .px(8.0)
            .radius(3.0)
            .center()
            .gap(6.0)
            .fill(bg)
            .hover_fill(if is_active {
                theme.plate_bg
            } else {
                theme.control_bg
            })
            .motion(if theme.reduced_motion {
                Spring::NONE
            } else {
                Spring::new(0.16, 0.0)
            })
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut VeyanceApp, tx: &mut Tx| handler(s, idx, tx));

        if let Some(ic) = glyph {
            cell = cell.child(icon(*ic, 12.5).color(fg));
        }
        cell = cell.child(
            text(*label)
                .font(TextStyle::new(12.0, 500.0).lh(14.0))
                .font_features([(*b"tnum", 1)])
                .color(fg),
        );
        shell = shell.child(cell);
    }

    shell
}
