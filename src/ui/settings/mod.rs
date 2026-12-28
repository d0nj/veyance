mod network;
mod queues;
mod storage;

use rune::{Cursor, El, ScrollSpec, TextStyle, col, el, row, text};
use rune_kit::scroll_bar;

use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;

pub(super) fn section(title: &'static str, body: El, theme: &VeyanceTheme) -> El {
    col()
        .w_full()
        .gap(12.0)
        .child(
            text(title)
                .font(TextStyle::new(14.0, 600.0).lh(18.0))
                .color(theme.fg),
        )
        .child(body)
}

pub(super) fn setting_row(
    title: &'static str,
    desc: Option<&'static str>,
    control: El,
    theme: &VeyanceTheme,
) -> El {
    let mut left = col().grow(1.0).min_w(0.0).gap(2.0).child(
        text(title)
            .font(TextStyle::new(13.0, 500.0).lh(18.0))
            .color(theme.fg),
    );
    if let Some(d) = desc {
        left = left.child(
            text(d)
                .font(TextStyle::new(12.0, 400.0).lh(16.0))
                .color(theme.fg_muted)
                .wrap(),
        );
    }
    row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(16.0)
        .py(12.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], theme.border_subtle)
        .child(left)
        .child(control)
}

pub(super) fn stepper(
    key_prefix: String,
    value: u8,
    on_dec: impl Fn(&mut VeyanceApp) + 'static,
    on_inc: impl Fn(&mut VeyanceApp) + 'static,
    theme: &VeyanceTheme,
) -> El {
    row()
        .center_y()
        .gap(6.0)
        .child(
            el().key(format!("{key_prefix}-dec"))
                .size(26.0, 26.0)
                .radius(4.0)
                .center()
                .fill(theme.control_bg)
                .hover_fill(theme.control_hover)
                .border(1.0, theme.border_subtle)
                .cursor(Cursor::Pointer)
                .child(
                    text("-")
                        .font(TextStyle::new(14.0, 600.0).lh(16.0))
                        .color(theme.fg),
                )
                .on_press(on_dec),
        )
        .child(
            text(value.to_string())
                .font(TextStyle::new(13.0, 600.0).lh(18.0))
                .font_features([(*b"tnum", 1)])
                .color(theme.fg)
                .w(26.0)
                .center(),
        )
        .child(
            el().key(format!("{key_prefix}-inc"))
                .size(26.0, 26.0)
                .radius(4.0)
                .center()
                .fill(theme.control_bg)
                .hover_fill(theme.control_hover)
                .border(1.0, theme.border_subtle)
                .cursor(Cursor::Pointer)
                .child(
                    text("+")
                        .font(TextStyle::new(14.0, 600.0).lh(16.0))
                        .color(theme.fg),
                )
                .on_press(on_inc),
        )
}

pub fn settings_view(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    let dir_str = app
        .snapshot
        .config
        .default_dir
        .to_string_lossy()
        .into_owned();

    let inner = col()
        .w_full()
        .max_w(680.0)
        .gap(28.0)
        .child(section(
            "Storage",
            storage::storage_section(app, &dir_str, theme),
            theme,
        ))
        .child(section(
            "Performance",
            storage::performance_section(app, theme),
            theme,
        ))
        .child(section("Queues", queues::queues_section(app, theme), theme))
        .child(section("Proxy", network::proxy_section(app, theme), theme))
        .child(section(
            "Browser API",
            network::rpc_section(app, theme),
            theme,
        ))
        .child(section(
            "Behavior",
            network::behavior_section(app, theme),
            theme,
        ))
        .child(section(
            "Updates",
            network::updates_section(app, theme),
            theme,
        ))
        .child(section(
            "Runtime",
            network::runtime_section(app, dir_str, theme),
            theme,
        ));

    let viewport = col()
        .key("settings-scroll")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(col().w_full().items_center().px(24.0).py(24.0).child(inner));

    scroll_bar(
        &theme.kit,
        "settings-scroll",
        "settings-scrollbar",
        viewport,
    )
    .grow(1.0)
    .w_full()
    .min_h(0.0)
}
