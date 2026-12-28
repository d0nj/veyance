use rune::{El, TextStyle, col, row, text};
use veyance_core::{DownloadQueue, PostQueueAction};

use crate::format::{format_schedule_window, post_action_label};
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::controls::{machined_segment, machined_switch, spec_chip};
use crate::ui::settings::stepper;

fn queue_block(q: &DownloadQueue, theme: &VeyanceTheme) -> El {
    let qid = q.id.clone();
    let q_for_dec = q.clone();
    let q_for_inc = q.clone();
    let q_for_sched = q.clone();
    let q_for_win = q.clone();
    let q_for_action = q.clone();

    let window_idx = match (q.schedule.start_hour, q.schedule.end_hour) {
        (0, 6) => Some(0),
        (1, 7) => Some(1),
        (22, 6) => Some(2),
        (9, 17) => Some(3),
        _ => None,
    };

    let post_idx = match q.post_action {
        PostQueueAction::None => Some(0),
        PostQueueAction::Notify => Some(1),
        PostQueueAction::Sleep => Some(2),
        PostQueueAction::Shutdown => Some(3),
    };

    let mut title_row = row().center_y().gap(8.0).child(
        text(q.name.clone())
            .font(TextStyle::new(13.0, 600.0).lh(17.0))
            .color(theme.fg),
    );
    if q.schedule.enabled {
        title_row = title_row.child(spec_chip(
            format_schedule_window(&q.schedule),
            theme.paused,
            theme.paused_soft,
        ));
    }

    col()
        .key(format!("settings-queue-{qid}"))
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(4.0)
        .fill(theme.plate_bg)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(title_row)
                .child(
                    row()
                        .center_y()
                        .gap(8.0)
                        .child(
                            text("Max active")
                                .font(TextStyle::new(12.0, 500.0).lh(16.0))
                                .color(theme.fg_muted),
                        )
                        .child(stepper(
                            format!("settings-q-{qid}-conc"),
                            q.max_concurrent,
                            move |s| {
                                let mut next = q_for_dec.clone();
                                next.max_concurrent = next.max_concurrent.saturating_sub(1).max(1);
                                s.update_queue(next);
                            },
                            move |s| {
                                let mut next = q_for_inc.clone();
                                next.max_concurrent = (next.max_concurrent + 1).min(8);
                                s.update_queue(next);
                            },
                            theme,
                        )),
                ),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    text("Schedule window")
                        .font(TextStyle::new(12.0, 500.0).lh(16.0))
                        .color(theme.fg_muted),
                )
                .child(machined_switch(
                    format!("settings-q-{qid}-sched"),
                    format!("Enable schedule for {}", q.name),
                    q.schedule.enabled,
                    theme,
                    move |s: &mut VeyanceApp, _| {
                        let mut next = q_for_sched.clone();
                        next.schedule.enabled = !next.schedule.enabled;
                        s.update_queue(next);
                    },
                )),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    text("Active hours")
                        .font(TextStyle::new(12.0, 500.0).lh(16.0))
                        .color(theme.fg_muted),
                )
                .child(machined_segment(
                    format!("settings-q-{qid}-window"),
                    &[
                        ("00:00-06:00", None),
                        ("01:00-07:00", None),
                        ("22:00-06:00", None),
                        ("09:00-17:00", None),
                    ],
                    window_idx,
                    theme,
                    move |s: &mut VeyanceApp, idx, _| {
                        let mut next = q_for_win.clone();
                        let (sh, eh) = match idx {
                            0 => (0, 6),
                            1 => (1, 7),
                            2 => (22, 6),
                            _ => (9, 17),
                        };
                        next.schedule.start_hour = sh;
                        next.schedule.start_minute = 0;
                        next.schedule.end_hour = eh;
                        next.schedule.end_minute = 0;
                        next.schedule.enabled = true;
                        s.update_queue(next);
                    },
                )),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(12.0)
                .child(
                    text(format!("On finish ({})", post_action_label(q.post_action)))
                        .font(TextStyle::new(12.0, 500.0).lh(16.0))
                        .color(theme.fg_muted),
                )
                .child(machined_segment(
                    format!("settings-q-{qid}-post"),
                    &[
                        ("None", None),
                        ("Notify", None),
                        ("Sleep", None),
                        ("Shutdown", None),
                    ],
                    post_idx,
                    theme,
                    move |s: &mut VeyanceApp, idx, _| {
                        let mut next = q_for_action.clone();
                        next.post_action = match idx {
                            1 => PostQueueAction::Notify,
                            2 => PostQueueAction::Sleep,
                            3 => PostQueueAction::Shutdown,
                            _ => PostQueueAction::None,
                        };
                        s.update_queue(next);
                    },
                )),
        )
}

pub(super) fn queues_section(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    let mut body = col().w_full().gap(12.0);
    for q in &app.snapshot.queues {
        body = body.child(queue_block(q, theme));
    }
    body
}
