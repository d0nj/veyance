use rune::{El, FileDialogOptions, Key, KeyEvent, TextStyle, Tx, col, icon, row, text};
use rune_kit::TextInput;

use crate::icons;
use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::controls::{machined_segment, machined_switch, plate_btn};
use crate::ui::settings::{setting_row, stepper};

pub(super) fn storage_section(app: &VeyanceApp, dir_str: &str, theme: &VeyanceTheme) -> El {
    let cfg = &app.snapshot.config;

    col()
        .w_full()
        .child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .py(12.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], theme.border_subtle)
                .child(
                    row()
                        .grow(1.0)
                        .min_w(0.0)
                        .h(32.0)
                        .px(10.0)
                        .radius(4.0)
                        .center_y()
                        .gap(8.0)
                        .fill(theme.plate_bg)
                        .border(1.0, theme.border_subtle)
                        .child(icon(&icons::FOLDER, 14.0).color(theme.fg_muted))
                        .child(
                            text(dir_str.to_owned())
                                .font(TextStyle::new(12.5, 400.0).lh(16.0))
                                .color(theme.fg_muted)
                                .truncate_middle()
                                .grow(1.0),
                        ),
                )
                .child(plate_btn(
                    "settings-choose-dir",
                    "Choose folder",
                    None,
                    32.0,
                    false,
                    theme,
                    |s: &mut VeyanceApp, tx: &mut Tx| {
                        let options = FileDialogOptions {
                            title: String::from("Default Download Directory"),
                            directory: Some(s.snapshot.config.default_dir.clone()),
                            ..FileDialogOptions::default()
                        };
                        tx.open_folder(options, |s: &mut VeyanceApp, res, tx| {
                            if let Ok(Some(path)) = res {
                                let mut next = s.snapshot.config.clone();
                                next.default_dir = path;
                                s.update_config(next);
                                s.show_toast("Updated default download folder", false, Some(tx));
                            }
                        });
                    },
                )),
        )
        .child(setting_row(
            "Organize into category subfolders",
            Some("Sort into Archives, Programs, Media, Documents, or Other"),
            machined_switch(
                "settings-cat-folders",
                "Organize into category subfolders",
                cfg.organize_by_category,
                theme,
                |s: &mut VeyanceApp, _| {
                    let mut next = s.snapshot.config.clone();
                    next.organize_by_category = !next.organize_by_category;
                    s.update_config(next);
                },
            ),
            theme,
        ))
        .child(setting_row(
            "Export URLs",
            None,
            plate_btn(
                "settings-export-urls",
                "Export (.txt)",
                Some(&icons::EXPORT_FILE),
                28.0,
                false,
                theme,
                |s: &mut VeyanceApp, tx: &mut Tx| {
                    let options = FileDialogOptions {
                        title: String::from("Export Veyance URL List"),
                        directory: Some(s.snapshot.config.default_dir.clone()),
                        ..FileDialogOptions::default()
                    };
                    tx.save_file(options, |s: &mut VeyanceApp, res, tx| {
                        if let Ok(Some(path)) = res {
                            if let Some(engine) = &s.engine {
                                engine.export_urls(path);
                            } else {
                                s.show_toast("Exported URLs (preview mode)", false, Some(tx));
                            }
                        }
                    });
                },
            ),
            theme,
        ))
}

pub(super) fn performance_section(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    const MIB: u64 = 1024 * 1024;
    let cfg = &app.snapshot.config;
    let selected_limit_idx = match cfg.global_speed_limit_bps {
        None => Some(0),
        Some(v) if v == 5 * MIB => Some(1),
        Some(v) if v == 25 * MIB => Some(2),
        Some(v) if v == 100 * MIB => Some(3),
        Some(_) => None,
    };

    let speed_presets = machined_segment(
        "settings-speed-presets",
        &[
            ("Unlimited", None),
            ("5 MB/s", None),
            ("25 MB/s", None),
            ("100 MB/s", None),
        ],
        selected_limit_idx,
        theme,
        |s: &mut VeyanceApp, idx, _| {
            let bps = match idx {
                1 => Some(5 * MIB),
                2 => Some(25 * MIB),
                3 => Some(100 * MIB),
                _ => None,
            };
            s.set_speed_limit_bps(bps);
        },
    );

    let custom_speed = row()
        .center_y()
        .gap(8.0)
        .child(
            TextInput::new(&app.settings_form.speed_limit_mb)
                .placeholder("Custom MB/s")
                .width(Some(120.0))
                .height(28.0)
                .on_edit(|s: &mut VeyanceApp| &mut s.settings_form.speed_limit_mb)
                .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
                    if ev.key == Key::Enter {
                        s.apply_speed_limit_input(Some(tx));
                        return true;
                    }
                    false
                })
                .build(&theme.kit)
                .key("settings-speed-input"),
        )
        .child(plate_btn(
            "settings-speed-apply",
            "Apply",
            None,
            28.0,
            false,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.apply_speed_limit_input(Some(tx)),
        ));

    let ua_control = row()
        .center_y()
        .gap(8.0)
        .child(
            TextInput::new(&app.settings_form.user_agent)
                .placeholder("Veyance/0.1")
                .width(Some(190.0))
                .height(28.0)
                .on_edit(|s: &mut VeyanceApp| &mut s.settings_form.user_agent)
                .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
                    if ev.key == Key::Enter {
                        s.apply_user_agent_input(Some(tx));
                        return true;
                    }
                    false
                })
                .build(&theme.kit)
                .key("settings-ua-input"),
        )
        .child(plate_btn(
            "settings-ua-save",
            "Save",
            None,
            28.0,
            false,
            theme,
            |s: &mut VeyanceApp, tx: &mut Tx| s.apply_user_agent_input(Some(tx)),
        ));

    col()
        .w_full()
        .child(setting_row(
            "Max concurrent downloads",
            None,
            stepper(
                String::from("settings-concurrent"),
                cfg.max_concurrent,
                |s| {
                    let mut next = s.snapshot.config.clone();
                    next.max_concurrent = next.max_concurrent.saturating_sub(1).max(1);
                    s.update_config(next);
                },
                |s| {
                    let mut next = s.snapshot.config.clone();
                    next.max_concurrent = (next.max_concurrent + 1).min(8);
                    s.update_config(next);
                },
                theme,
            ),
            theme,
        ))
        .child(setting_row(
            "Connections per download",
            Some("Parallel range connections per file"),
            stepper(
                String::from("settings-connections"),
                cfg.default_connections,
                |s| {
                    let mut next = s.snapshot.config.clone();
                    next.default_connections = next.default_connections.saturating_sub(1).max(1);
                    s.update_config(next);
                },
                |s| {
                    let mut next = s.snapshot.config.clone();
                    next.default_connections = (next.default_connections + 1).min(16);
                    s.update_config(next);
                },
                theme,
            ),
            theme,
        ))
        .child(
            col()
                .w_full()
                .gap(8.0)
                .pb(12.0)
                .child(setting_row(
                    "Global speed limit",
                    None,
                    speed_presets,
                    theme,
                ))
                .child(row().w_full().justify_end().child(custom_speed)),
        )
        .child(setting_row("HTTP User-Agent", None, ua_control, theme))
}
