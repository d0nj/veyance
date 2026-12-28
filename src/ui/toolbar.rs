use rune::{El, TextEdit, TextStyle, Tx, el, row, text};
use rune_kit::TextInput;

use crate::icons;
use crate::state::{AddTab, NavView, TransferFilter, VeyanceApp};
use crate::theme::{SidebarMetrics, VeyanceTheme};
use crate::ui::controls::{ghost_icon_btn, plate_btn, primary_btn};

pub fn toolbar(
    app: &VeyanceApp,
    theme: &VeyanceTheme,
    trailing_chrome: f32,
    avail_width: f32,
) -> El {
    let m = SidebarMetrics::DEFAULT;
    let is_settings = app.nav == NavView::Settings;
    let compact = avail_width < 680.0;
    let narrow = avail_width < 460.0;
    let visible_count = app.filtered_indices().len();
    let failed_count = app.counts().failed;
    let is_empty_workspace = !is_settings && app.snapshot.downloads.is_empty();

    let left = row().center_y().gap(8.0).min_w(0.0).child(
        text(app.nav.title(&app.snapshot.queues))
            .font(TextStyle::new(14.0, 600.0).lh(18.0))
            .color(theme.fg)
            .truncate(),
    );

    let mut actions = row().center_y().gap(6.0);

    if !is_settings {
        let search_w = if compact { 128.0 } else { 196.0 };
        let search_input = TextInput::new(&app.search)
            .placeholder("Filter...")
            .leading_icon(&icons::SEARCH)
            .leading_icon_size(14.0)
            .clear_button()
            .width(Some(search_w))
            .height(28.0)
            .on_edit(|s: &mut VeyanceApp| &mut s.search)
            .on_action(|s: &mut VeyanceApp, _| {
                s.search = TextEdit::new("");
            })
            .build(&theme.kit)
            .key("toolbar-search");

        if !narrow {
            actions = actions.child(search_input);
        }

        if !compact && !is_empty_workspace {
            actions = actions.child(plate_btn(
                "toolbar-sort",
                format!("Sort: {}", app.sort.label()),
                Some(&icons::SORT),
                28.0,
                false,
                theme,
                |s: &mut VeyanceApp, _| {
                    s.sort = s.sort.next();
                },
            ));
        }

        if failed_count > 0 && !narrow {
            actions = actions.child(plate_btn(
                "toolbar-retry-failed",
                "Retry failed",
                Some(&icons::REFRESH),
                28.0,
                false,
                theme,
                |s: &mut VeyanceApp, tx: &mut Tx| s.retry_all_failed(Some(tx)),
            ));
        }

        if !compact {
            actions = actions.child(ghost_icon_btn(
                "toolbar-clipboard",
                &icons::CLIPBOARD,
                "Toggle clipboard link detection",
                app.snapshot.config.clipboard_monitor,
                false,
                theme,
                |s: &mut VeyanceApp, tx: &mut Tx| {
                    let mut next = s.snapshot.config.clone();
                    next.clipboard_monitor = !next.clipboard_monitor;
                    let enabled = next.clipboard_monitor;
                    s.update_config(next);
                    s.show_toast(
                        if enabled {
                            "Clipboard link detection enabled"
                        } else {
                            "Clipboard link detection disabled"
                        },
                        false,
                        Some(tx),
                    );
                },
            ));
        }

        actions = actions
            .child(ghost_icon_btn(
                "toolbar-pause-all",
                &icons::PAUSE,
                "Pause all active downloads",
                false,
                false,
                theme,
                |s: &mut VeyanceApp, tx: &mut Tx| s.pause_all(Some(tx)),
            ))
            .child(ghost_icon_btn(
                "toolbar-resume-all",
                &icons::PLAY,
                "Resume paused downloads",
                false,
                false,
                theme,
                |s: &mut VeyanceApp, tx: &mut Tx| s.resume_all(Some(tx)),
            ));

        if app.nav == NavView::Transfers(TransferFilter::Completed) && visible_count > 0 && !compact
        {
            actions = actions.child(plate_btn(
                "toolbar-clear-completed",
                "Clear completed",
                None,
                28.0,
                false,
                theme,
                |s: &mut VeyanceApp, tx: &mut Tx| s.clear_completed(Some(tx)),
            ));
        }

        if !narrow {
            actions = actions.child(ghost_icon_btn(
                "toolbar-inspector",
                &icons::INSPECTOR_TOGGLE,
                "Toggle inspector (Ctrl+I)",
                app.inspector_open,
                false,
                theme,
                |s: &mut VeyanceApp, _| s.inspector_open = !s.inspector_open,
            ));
        }
    }

    let add_label = if narrow { "Add" } else { "Add URL" };
    let add_is_primary = !app.add_form.open && !is_empty_workspace;
    let add_btn = if add_is_primary {
        primary_btn(
            "toolbar-add-url",
            add_label,
            Some(&icons::PLUS),
            28.0,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| {
                s.open_add_url(AddTab::Single, Some(tx));
            },
        )
    } else {
        plate_btn(
            "toolbar-add-url",
            add_label,
            Some(&icons::PLUS),
            28.0,
            app.add_form.open,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| {
                if s.add_form.open {
                    s.close_add_url();
                } else {
                    s.open_add_url(AddTab::Single, Some(tx));
                }
            },
        )
    };

    actions = actions.child(add_btn);

    let mut bar = row()
        .key("toolbar")
        .w_full()
        .h(m.band())
        .px(16.0)
        .center_y()
        .gap(12.0)
        .fill(theme.plate_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], theme.border_subtle)
        .window_drag()
        .child(left)
        .child(el().grow(1.0).h_full().window_drag())
        .child(actions);

    if trailing_chrome > 0.0 {
        bar = bar.child(el().w(trailing_chrome).h_full().window_drag());
    }

    bar
}

pub fn category_icon(cat: veyance_core::FileCategory) -> &'static rune::Icon {
    match cat {
        veyance_core::FileCategory::Archives => &icons::CAT_ARCHIVE,
        veyance_core::FileCategory::Programs => &icons::CAT_PROGRAM,
        veyance_core::FileCategory::Media => &icons::CAT_MEDIA,
        veyance_core::FileCategory::Documents => &icons::CAT_DOCUMENT,
        veyance_core::FileCategory::Other => &icons::CAT_FILE,
    }
}
