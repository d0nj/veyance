use rune::{Cursor, El, TextStyle, el, icon, row, text};

use crate::format::{format_ram_mb, format_speed};
use crate::icons;
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::controls::spec_chip;

pub fn status_bar(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    let snap = &app.snapshot;
    let is_active = snap.active_count > 0;
    let mono_style = TextStyle::new(11.0, 500.0).lh(14.0);

    let mut left = row().center_y().gap(12.0);
    if is_active {
        left = left.child(
            row()
                .center_y()
                .gap(6.0)
                .child(el().size(6.0, 6.0).radius(1.5).fill(theme.active))
                .child(
                    text(format!("{} active", snap.active_count))
                        .font(mono_style)
                        .font_features([(*b"tnum", 1)])
                        .color(theme.fg_muted),
                ),
        );
    }
    if snap.queued_count > 0 {
        left = left.child(
            text(format!("{} queued", snap.queued_count))
                .font(mono_style)
                .font_features([(*b"tnum", 1)])
                .color(theme.fg_faint),
        );
    }
    if !is_active && snap.queued_count == 0 {
        left = left.child(text("Idle").font(mono_style).color(theme.fg_faint));
    }

    if snap.rpc_running {
        left = left.child(spec_chip(
            format!("API :{}", snap.config.rpc_port),
            theme.completed,
            theme.completed_soft,
        ));
    }

    let cap_active = snap.config.global_speed_limit_bps.is_some();
    let speed_limit_label = match snap.config.global_speed_limit_bps {
        None => String::from("Unlimited"),
        Some(bps) => format!("Cap {}", format_speed(bps)),
    };

    let limit_pill = row()
        .key("status-speed-limit")
        .center_y()
        .gap(4.0)
        .px(6.0)
        .py(2.0)
        .radius(3.0)
        .fill(if cap_active {
            theme.paused_soft
        } else {
            theme.control_bg
        })
        .hover_fill(theme.control_hover)
        .cursor(Cursor::Pointer)
        .help("Click to cycle global speed limit")
        .on_press(|s: &mut VeyanceApp| s.cycle_speed_limit())
        .child(icon(&icons::GAUGE, 12.0).color(if cap_active {
            theme.paused
        } else {
            theme.fg_muted
        }))
        .child(
            text(speed_limit_label)
                .font(mono_style)
                .font_features([(*b"tnum", 1)])
                .color(if cap_active {
                    theme.paused
                } else {
                    theme.fg_muted
                }),
        );

    row()
        .key("status-bar")
        .w_full()
        .h(28.0)
        .px(16.0)
        .center_y()
        .gap(12.0)
        .fill(theme.plate_bg)
        .border_sides([1.0, 0.0, 0.0, 0.0], theme.border)
        .child(left)
        .child(el().grow(1.0))
        .child(
            row()
                .center_y()
                .gap(12.0)
                .child(
                    row()
                        .center_y()
                        .gap(4.0)
                        .child(icon(&icons::ACTIVE_ARROW, 12.0).color(if is_active {
                            theme.active
                        } else {
                            theme.fg_faint
                        }))
                        .child(
                            text(format_speed(snap.total_speed_bps))
                                .font(mono_style)
                                .font_features([(*b"tnum", 1)])
                                .color(if is_active { theme.fg } else { theme.fg_muted }),
                        ),
                )
                .child(
                    text(format!("{} conn", snap.active_connections))
                        .font(mono_style)
                        .font_features([(*b"tnum", 1)])
                        .color(theme.fg_muted),
                )
                .child(limit_pill)
                .child(
                    text(format!(
                        "{} RAM",
                        format_ram_mb(snap.memory.working_set_bytes)
                    ))
                    .font(mono_style)
                    .font_features([(*b"tnum", 1)])
                    .color(theme.fg_faint),
                ),
        )
}
