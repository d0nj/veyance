use rune::{Align, El, TextStyle, col, el, row, text};
use veyance_core::{DownloadRecord, SegmentStatus};

use crate::format::{format_eta, format_speed};
use crate::theme::VeyanceTheme;
use crate::ui::controls::spec_chip;

pub(super) fn throughput_well(rec: &DownloadRecord, theme: &VeyanceTheme) -> El {
    let samples = rec.speed_samples();
    let max_kib = samples.iter().copied().max().unwrap_or(1).max(1);

    let mut bars = row().w_full().h(56.0).items_end().gap(2.0).pt(4.0);

    let pad_count = 40usize.saturating_sub(samples.len());
    for _ in 0..pad_count {
        bars = bars.child(el().grow(1.0).h(2.0).fill(theme.well_track));
    }
    for &sample in samples {
        let ratio = (sample as f32 / max_kib as f32).clamp(0.0, 1.0);
        let h = (ratio * 48.0).max(2.0);
        bars = bars.child(el().grow(1.0).h(h).fill(if sample > 0 {
            theme.well_accent
        } else {
            theme.well_track
        }));
    }

    let stat_col = |label: &'static str, val: String| {
        col()
            .grow(1.0)
            .gap(2.0)
            .child(
                text(label)
                    .font(TextStyle::new(11.0, 500.0).lh(14.0))
                    .color(theme.well_fg_muted),
            )
            .child(
                text(val)
                    .font(TextStyle::new(12.5, 600.0).lh(16.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.well_fg),
            )
    };

    col()
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .radius(4.0)
        .fill(theme.well_bg)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(
                    text("Throughput")
                        .font(TextStyle::new(12.0, 600.0).lh(15.0))
                        .color(theme.well_fg),
                )
                .child(
                    text(format!(
                        "{} / {} conn",
                        rec.active_connections, rec.max_connections
                    ))
                    .font(TextStyle::new(11.0, 500.0).lh(14.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.well_accent),
                ),
        )
        .child(bars)
        .child(el().w_full().h(1.0).fill(theme.well_track))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(stat_col("Current", format_speed(rec.speed_bps)))
                .child(stat_col("Peak", format_speed(rec.peak_speed_bps)))
                .child(stat_col("ETA", format_eta(rec.eta_secs))),
        )
}

pub(super) fn segments_section(rec: &DownloadRecord, theme: &VeyanceTheme) -> El {
    let header_meta = if rec.segments.len() == 1 {
        String::from("1 segment")
    } else {
        format!("{} segments", rec.segments.len())
    };
    let has_mirrors = !rec.mirrors.is_empty();

    let mut list = col().w_full().gap(6.0).child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(
                text("Segments")
                    .font(TextStyle::new(12.0, 600.0).lh(16.0))
                    .color(theme.fg),
            )
            .child(
                text(header_meta)
                    .font(TextStyle::new(11.0, 500.0).lh(14.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.fg_faint),
            ),
    );

    for seg in &rec.segments {
        let len = seg.len().max(1);
        let frac = (seg.downloaded as f32 / len as f32).clamp(0.0, 1.0);
        let bar_color = match seg.status {
            SegmentStatus::Completed => theme.completed,
            SegmentStatus::Active => theme.well_accent,
            SegmentStatus::Retrying => theme.retrying,
            SegmentStatus::Pending => theme.fg_muted,
        };

        let mut mini_bar = row().grow(1.0).h(4.0).fill(theme.well_bg);
        if frac > 0.001 {
            mini_bar = mini_bar.child(el().grow(frac).h_full().fill(bar_color));
        }
        if frac < 0.999 {
            mini_bar = mini_bar.child(el().grow(1.0 - frac).h_full());
        }

        let mut seg_row = row().w_full().center_y().gap(8.0).child(
            text(format!("#{}", seg.id + 1))
                .font(TextStyle::new(11.0, 500.0).lh(14.0))
                .font_features([(*b"tnum", 1)])
                .color(theme.fg_muted)
                .w(20.0),
        );
        if has_mirrors {
            seg_row = seg_row.child(spec_chip(
                format!("M{}", seg.mirror_idx),
                theme.steel,
                theme.steel_soft,
            ));
        }
        seg_row = seg_row.child(mini_bar).child(
            text(format!("{:.0}%", frac * 100.0))
                .font(TextStyle::new(11.0, 500.0).lh(14.0))
                .font_features([(*b"tnum", 1)])
                .color(theme.fg_faint)
                .w(34.0)
                .align(Align::End),
        );
        list = list.child(seg_row);
    }

    list
}
