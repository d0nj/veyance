use rune::{Color, Cursor, El, Icon, ScrollSpec, Spring, TextStyle, col, el, icon, row, text};
use veyance_core::{DEFAULT_QUEUE_ID, FileCategory, NIGHT_QUEUE_ID};

use crate::icons;
use crate::state::{NavView, TransferFilter, VeyanceApp};
use crate::theme::{SidebarMetrics, VeyanceTheme};

struct NavRowSpec {
    key: String,
    label: String,
    glyph: &'static Icon,
    count: usize,
    tag: Option<String>,
    dot_color: Option<Color>,
    target: NavView,
}

fn nav_row(
    spec: NavRowSpec,
    selected: bool,
    collapsed: bool,
    theme: &VeyanceTheme,
    m: SidebarMetrics,
) -> El {
    let fg = if selected {
        theme.rail_fg
    } else {
        theme.rail_fg_muted
    };
    let icon_color = if selected {
        theme.rail_accent
    } else {
        theme.rail_fg_muted
    };
    let bg = if selected {
        theme.rail_selected
    } else {
        Color::TRANSPARENT
    };

    let target = spec.target;
    let mut item = row()
        .key(spec.key)
        .w_full()
        .h(m.row)
        .px(m.inset())
        .radius(m.radius)
        .center_y()
        .gap(m.gap)
        .fill(bg)
        .hover_fill(if selected {
            theme.rail_selected
        } else {
            theme.rail_hover
        })
        .cursor(Cursor::Pointer)
        .help(spec.label.clone())
        .on_press(move |s: &mut VeyanceApp| {
            s.nav = target.clone();
            s.confirm_delete = None;
        });

    if collapsed {
        let mut icon_box = el()
            .size(m.icon, m.icon)
            .center()
            .child(icon(spec.glyph, m.icon).color(icon_color));
        if (spec.count > 0 || spec.tag.is_some())
            && let Some(dot) = spec.dot_color
        {
            icon_box = icon_box.child(
                el().pin(None, Some(-2.0), Some(-3.0), None)
                    .size(5.0, 5.0)
                    .radius(1.5)
                    .fill(dot),
            );
        }
        item = item.child(icon_box);
    } else {
        item = item
            .child(icon(spec.glyph, m.icon).color(icon_color))
            .child(
                text(spec.label)
                    .font(TextStyle::new(12.5, 500.0).lh(16.0))
                    .color(fg)
                    .truncate()
                    .grow(1.0),
            );
        if let Some(tag) = spec.tag {
            item = item.child(
                text(tag)
                    .font(TextStyle::new(10.5, 500.0).lh(13.0))
                    .font_features([(*b"tnum", 1)])
                    .color(theme.paused)
                    .px(5.0)
                    .py(1.0)
                    .radius(3.0)
                    .fill(theme.paused_soft),
            );
        }
        if spec.count > 0 {
            let badge_color = spec.dot_color.unwrap_or(theme.rail_fg_faint);
            item = item.child(
                el().w(m.icon).h(m.icon).center().child(
                    text(spec.count.to_string())
                        .font(TextStyle::new(11.0, 500.0).lh(14.0))
                        .font_features([(*b"tnum", 1)])
                        .color(if selected {
                            theme.rail_accent
                        } else {
                            badge_color
                        }),
                ),
            );
        }
    }

    item
}

fn section_heading(
    label: &'static str,
    collapsed: bool,
    theme: &VeyanceTheme,
    m: SidebarMetrics,
) -> El {
    let mut box_el = row()
        .w_full()
        .h(m.label_h())
        .pl(m.inset() + m.nudge())
        .center_y();
    if !collapsed {
        box_el = box_el.child(
            text(label)
                .font(TextStyle::new(11.0, 500.0).lh(14.0))
                .color(theme.rail_fg_faint),
        );
    }
    box_el
}

pub fn sidebar(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    let m = SidebarMetrics::DEFAULT;
    let collapsed = app.sidebar_collapsed;
    let counts = app.counts();

    let collapse_btn = el()
        .key("sidebar-toggle-btn")
        .size(m.row, m.row)
        .radius(m.radius)
        .center()
        .hover_fill(theme.rail_hover)
        .cursor(Cursor::Pointer)
        .help(if collapsed {
            "Expand sidebar (Ctrl+B)"
        } else {
            "Collapse sidebar (Ctrl+B)"
        })
        .child(icon(&icons::SIDEBAR_TOGGLE, m.icon).color(theme.rail_fg_muted))
        .on_press(|s: &mut VeyanceApp| {
            s.sidebar_collapsed = !s.sidebar_collapsed;
        });

    let header = if collapsed {
        row()
            .key("sidebar-header")
            .w_full()
            .h(m.band())
            .px(m.pad)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], theme.rail_border)
            .window_drag()
            .child(collapse_btn)
    } else {
        row()
            .key("sidebar-header")
            .w_full()
            .h(m.band())
            .px(m.pad)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], theme.rail_border)
            .window_drag()
            .child(
                row()
                    .pl(m.inset())
                    .gap(m.gap)
                    .center_y()
                    .grow(1.0)
                    .child(icon(&icons::BRAND_MARK, m.icon).color(theme.rail_accent))
                    .child(
                        text("Veyance")
                            .font(TextStyle::new(14.0, 600.0).lh(18.0))
                            .color(theme.rail_fg),
                    ),
            )
            .child(collapse_btn)
    };

    let row_item = |spec: NavRowSpec| {
        let selected = app.nav == spec.target;
        nav_row(spec, selected, collapsed, theme, m)
    };

    let transfers_section = col()
        .w_full()
        .gap(0.0)
        .child(section_heading("Transfers", collapsed, theme, m))
        .child(row_item(NavRowSpec {
            key: String::from("nav-all"),
            label: String::from("All Downloads"),
            glyph: &icons::ALL_DOWNLOADS,
            count: counts.all,
            tag: None,
            dot_color: None,
            target: NavView::Transfers(TransferFilter::All),
        }))
        .child(row_item(NavRowSpec {
            key: String::from("nav-active"),
            label: String::from("Active"),
            glyph: &icons::ACTIVE_ARROW,
            count: counts.active,
            tag: None,
            dot_color: Some(theme.rail_accent),
            target: NavView::Transfers(TransferFilter::Active),
        }))
        .child(row_item(NavRowSpec {
            key: String::from("nav-queued"),
            label: String::from("Queued & Paused"),
            glyph: &icons::QUEUED_CLOCK,
            count: counts.queued,
            tag: None,
            dot_color: Some(theme.paused),
            target: NavView::Transfers(TransferFilter::Queued),
        }))
        .child(row_item(NavRowSpec {
            key: String::from("nav-completed"),
            label: String::from("Completed"),
            glyph: &icons::COMPLETED_CHECK,
            count: counts.completed,
            tag: None,
            dot_color: Some(theme.completed),
            target: NavView::Transfers(TransferFilter::Completed),
        }))
        .child(row_item(NavRowSpec {
            key: String::from("nav-failed"),
            label: String::from("Failed"),
            glyph: &icons::FAILED_ALERT,
            count: counts.failed,
            tag: None,
            dot_color: Some(theme.failed),
            target: NavView::Transfers(TransferFilter::Failed),
        }));

    let mut queues_section = col()
        .w_full()
        .gap(0.0)
        .child(section_heading("Queues", collapsed, theme, m));

    for queue in &app.snapshot.queues {
        let q_count = app.queue_count(&queue.id);
        let sched_tag = if queue.schedule.enabled {
            Some(format!(
                "{:02}:{:02}",
                queue.schedule.start_hour, queue.schedule.start_minute
            ))
        } else {
            None
        };
        let glyph = if queue.id == NIGHT_QUEUE_ID {
            &icons::MOON
        } else if queue.id == DEFAULT_QUEUE_ID {
            &icons::QUEUE_LAYERS
        } else {
            &icons::QUEUED_CLOCK
        };
        queues_section = queues_section.child(row_item(NavRowSpec {
            key: format!("nav-queue-{}", queue.id),
            label: queue.name.clone(),
            glyph,
            count: q_count,
            tag: sched_tag,
            dot_color: if queue.schedule.enabled {
                Some(theme.paused)
            } else {
                None
            },
            target: NavView::Queue(queue.id.clone()),
        }));
    }

    let categories_section = col()
        .w_full()
        .gap(0.0)
        .child(section_heading("Categories", collapsed, theme, m))
        .child(row_item(NavRowSpec {
            key: String::from("nav-cat-archives"),
            label: String::from("Archives"),
            glyph: &icons::CAT_ARCHIVE,
            count: counts.archives,
            tag: None,
            dot_color: None,
            target: NavView::Category(FileCategory::Archives),
        }))
        .child(row_item(NavRowSpec {
            key: String::from("nav-cat-programs"),
            label: String::from("Programs"),
            glyph: &icons::CAT_PROGRAM,
            count: counts.programs,
            tag: None,
            dot_color: None,
            target: NavView::Category(FileCategory::Programs),
        }))
        .child(row_item(NavRowSpec {
            key: String::from("nav-cat-media"),
            label: String::from("Media"),
            glyph: &icons::CAT_MEDIA,
            count: counts.media,
            tag: None,
            dot_color: None,
            target: NavView::Category(FileCategory::Media),
        }))
        .child(row_item(NavRowSpec {
            key: String::from("nav-cat-documents"),
            label: String::from("Documents"),
            glyph: &icons::CAT_DOCUMENT,
            count: counts.documents,
            tag: None,
            dot_color: None,
            target: NavView::Category(FileCategory::Documents),
        }))
        .child(row_item(NavRowSpec {
            key: String::from("nav-cat-other"),
            label: String::from("Other"),
            glyph: &icons::CAT_FILE,
            count: counts.other,
            tag: None,
            dot_color: None,
            target: NavView::Category(FileCategory::Other),
        }));

    let nav_body = col()
        .key("sidebar-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .px(m.pad)
        .py(m.pad)
        .gap(m.section_gap())
        .child(transfers_section)
        .child(queues_section)
        .child(categories_section);

    let footer = row()
        .key("sidebar-footer")
        .w_full()
        .h(m.band())
        .px(m.pad)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], theme.rail_border)
        .child(row_item(NavRowSpec {
            key: String::from("nav-settings"),
            label: String::from("Settings"),
            glyph: &icons::SETTINGS,
            count: 0,
            tag: None,
            dot_color: None,
            target: NavView::Settings,
        }));

    col()
        .key("sidebar")
        .w(m.width(collapsed))
        .h_full()
        .fill(theme.rail_bg)
        .border_sides([0.0, 1.0, 0.0, 0.0], theme.rail_border)
        .motion(if theme.reduced_motion {
            Spring::NONE
        } else {
            Spring::new(0.22, 0.0)
        })
        .child(header)
        .child(nav_body)
        .child(footer)
}
