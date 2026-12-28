use rune::{El, el, row};
use veyance_core::{DownloadRecord, DownloadStatus, SegmentStatus};

use crate::theme::VeyanceTheme;
use crate::ui::controls::status_colors;

pub fn segment_lane_tape(rec: &DownloadRecord, theme: &VeyanceTheme) -> El {
    let (primary_fg, _) = status_colors(rec.status, theme);

    let mut trough = row()
        .w_full()
        .h(8.0)
        .px(2.0)
        .py(2.0)
        .gap(2.0)
        .radius(2.0)
        .fill(theme.well_bg)
        .clip_rounded(2.0);

    if let Some(total) = rec.total_bytes
        && total > 0
        && !rec.segments.is_empty()
    {
        for seg in &rec.segments {
            let seg_len = seg.len().max(1);
            let weight = (seg_len as f32 / total as f32).max(0.01);
            let frac = (seg.downloaded as f32 / seg_len as f32).clamp(0.0, 1.0);
            let (seg_color, show_head) = match seg.status {
                SegmentStatus::Completed => (theme.completed, false),
                SegmentStatus::Active => (theme.well_accent, frac > 0.02 && frac < 0.99),
                SegmentStatus::Retrying => (theme.retrying, false),
                SegmentStatus::Pending => {
                    if rec.status == DownloadStatus::Paused {
                        (theme.paused.alpha(0.75), false)
                    } else if rec.status == DownloadStatus::Failed {
                        (theme.failed, false)
                    } else {
                        (theme.well_accent.alpha(0.45), false)
                    }
                }
            };

            let mut slot = row().grow(weight).h_full().fill(theme.well_track);
            if frac > 0.001 {
                let mut fill_el = row().grow(frac).h_full().fill(seg_color);
                if show_head {
                    fill_el = fill_el
                        .child(el().grow(1.0).h_full())
                        .child(el().w(2.0).h_full().fill(theme.cursor_cap));
                }
                slot = slot.child(fill_el);
            }
            if frac < 0.999 {
                slot = slot.child(el().grow(1.0 - frac).h_full());
            }
            trough = trough.child(slot);
        }
        return trough;
    }

    let frac = rec.progress().unwrap_or(0.0).clamp(0.0, 1.0);
    let mut single = row().grow(1.0).h_full().fill(theme.well_track);
    if frac > 0.001 {
        let bar_color = if rec.status == DownloadStatus::Downloading {
            theme.well_accent
        } else {
            primary_fg
        };
        single = single.child(el().grow(frac).h_full().fill(bar_color));
    }
    if frac < 0.999 {
        single = single.child(el().grow(1.0 - frac).h_full());
    }
    trough.child(single)
}
