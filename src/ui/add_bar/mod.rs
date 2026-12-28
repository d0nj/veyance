mod batch;
mod single;

use rune::{Cursor, El, FileDialogOptions, TextStyle, Tx, col, el, icon, row, text};
use veyance_core::{DEFAULT_QUEUE_ID, NIGHT_QUEUE_ID};

use crate::icons;
use crate::state::{AddTab, VeyanceApp};
use crate::theme::VeyanceTheme;
use crate::ui::controls::{ghost_icon_btn, plate_btn};

fn tab_pill(
    key: &'static str,
    label: &'static str,
    active: bool,
    target: AddTab,
    theme: &VeyanceTheme,
) -> El {
    row()
        .key(key)
        .h(24.0)
        .px(10.0)
        .radius(4.0)
        .center()
        .fill(if active {
            theme.accent_soft
        } else {
            theme.control_bg
        })
        .hover_fill(if active {
            theme.accent_soft
        } else {
            theme.control_hover
        })
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut VeyanceApp, tx: &mut Tx| {
            s.add_form.tab = target;
            s.add_form.error = None;
            match target {
                AddTab::Single => tx.focus("add-url-input", false),
                AddTab::Batch => tx.focus("add-batch-input", false),
            }
        })
        .child(
            text(label)
                .font(TextStyle::new(12.0, 500.0).lh(14.0))
                .color(if active { theme.accent } else { theme.fg_muted }),
        )
}

pub(super) fn queue_toggle(queue_id: &str, theme: &VeyanceTheme) -> El {
    let is_night = queue_id == NIGHT_QUEUE_ID;
    plate_btn(
        "add-queue-toggle",
        if is_night {
            "Night Queue"
        } else {
            "Main Queue"
        },
        Some(if is_night {
            &icons::MOON
        } else {
            &icons::QUEUE_LAYERS
        }),
        28.0,
        is_night,
        theme,
        |s: &mut VeyanceApp, _| {
            s.add_form.queue_id = if s.add_form.queue_id == NIGHT_QUEUE_ID {
                String::from(DEFAULT_QUEUE_ID)
            } else {
                String::from(NIGHT_QUEUE_ID)
            };
        },
    )
}

pub fn add_bar(app: &VeyanceApp, theme: &VeyanceTheme, pane_w: f32) -> El {
    let header_tabs = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(tab_pill(
            "add-tab-single",
            "Single URL",
            app.add_form.tab == AddTab::Single,
            AddTab::Single,
            theme,
        ))
        .child(tab_pill(
            "add-tab-batch",
            "Batch / URLs",
            app.add_form.tab == AddTab::Batch,
            AddTab::Batch,
            theme,
        ))
        .child(el().grow(1.0))
        .child(plate_btn(
            "add-url-import-txt",
            "Import .txt",
            Some(&icons::IMPORT_FILE),
            24.0,
            false,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.open_import_url_file_dialog(tx),
        ))
        .child(ghost_icon_btn(
            "add-url-close",
            &icons::CLOSE,
            "Close (Escape)",
            false,
            false,
            theme,
            |s: &mut VeyanceApp, _| s.close_add_url(),
        ));

    let mut container = col()
        .key("add-url-bar")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(10.0)
        .fill(theme.plate_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], theme.border)
        .child(header_tabs);

    let dir_str = app.add_form.save_dir.to_string_lossy().into_owned();
    let dir_box = row()
        .grow(1.0)
        .min_w(120.0)
        .h(28.0)
        .px(8.0)
        .radius(4.0)
        .center_y()
        .gap(6.0)
        .fill(theme.deck_bg)
        .border(1.0, theme.border_subtle)
        .child(icon(&icons::FOLDER, 14.0).color(theme.fg_muted))
        .child(
            text(dir_str)
                .font(TextStyle::new(12.0, 400.0).lh(15.0))
                .color(theme.fg_muted)
                .truncate_middle()
                .grow(1.0),
        );

    let browse_btn = plate_btn(
        "add-url-browse",
        "Browse",
        None,
        28.0,
        false,
        theme,
        |s: &mut VeyanceApp, tx: &mut Tx| {
            let options = FileDialogOptions {
                title: String::from("Choose Download Folder"),
                directory: Some(s.add_form.save_dir.clone()),
                ..FileDialogOptions::default()
            };
            tx.open_folder(options, |s: &mut VeyanceApp, res, _| {
                if let Ok(Some(path)) = res {
                    s.add_form.save_dir = path;
                }
            });
        },
    );

    container = match app.add_form.tab {
        AddTab::Single => single::single_body(app, theme, container, dir_box, browse_btn, pane_w),
        AddTab::Batch => batch::batch_body(app, theme, container, dir_box, browse_btn),
    };

    if let Some(err) = &app.add_form.error {
        container = container.child(
            row()
                .center_y()
                .gap(6.0)
                .child(icon(&icons::FAILED_ALERT, 14.0).color(theme.failed))
                .child(
                    text(err.clone())
                        .font(TextStyle::new(12.0, 500.0).lh(16.0))
                        .color(theme.failed),
                ),
        );
    }

    container
}
