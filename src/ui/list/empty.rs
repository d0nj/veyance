use rune::{
    Align, ClipboardContent, El, Key, KeyEvent, PointerPress, TextEdit, TextStyle, Tx, col, icon,
    row, text,
};
use rune_kit::TextInput;

use crate::icons;
use crate::state::{NavView, TransferFilter, VeyanceApp};
use crate::theme::VeyanceTheme;
use crate::ui::context_menu::open_workspace_context_menu;
use crate::ui::controls::{plate_btn, primary_btn};

pub(super) fn empty_state(app: &VeyanceApp, theme: &VeyanceTheme) -> El {
    if !app.snapshot.downloads.is_empty() {
        return col()
            .key("empty-filtered")
            .w_full()
            .grow(1.0)
            .center()
            .gap(12.0)
            .padding(32.0)
            .child(
                text("No matching downloads")
                    .font(TextStyle::new(15.0, 600.0).lh(20.0))
                    .color(theme.fg),
            )
            .child(
                text("Clear your filter or switch back to All Downloads.")
                    .font(TextStyle::new(13.0, 400.0).lh(18.0))
                    .color(theme.fg_muted)
                    .align(Align::Center),
            )
            .child(plate_btn(
                "empty-clear-filter",
                "Clear filter",
                None,
                30.0,
                false,
                theme,
                |s: &mut VeyanceApp, _| {
                    s.search = TextEdit::new("");
                    s.nav = NavView::Transfers(TransferFilter::All);
                },
            ));
    }

    let url_input = TextInput::new(&app.add_form.url)
        .placeholder("Paste URL, multiple lines, or cURL")
        .width(None)
        .height(34.0)
        .invalid(app.add_form.error.is_some())
        .on_edit(|s: &mut VeyanceApp| &mut s.add_form.url)
        .on_input_paste(|s: &mut VeyanceApp, clip: &ClipboardContent, tx: &mut Tx| {
            s.handle_single_input_paste(clip, tx)
        })
        .on_key_preview(|s: &mut VeyanceApp, ev: &KeyEvent, tx: &mut Tx| {
            if ev.key == Key::Enter {
                s.submit_add_url(Some(tx));
                return true;
            }
            false
        })
        .build(&theme.kit)
        .grow(1.0)
        .min_w(0.0)
        .key("empty-url-input");

    let import_btn = plate_btn(
        "empty-import-txt",
        "Import .txt",
        Some(&icons::IMPORT_FILE),
        34.0,
        false,
        theme,
        |s: &mut VeyanceApp, tx: &mut Tx| s.open_import_url_file_dialog(tx),
    );

    let start_btn = primary_btn(
        "empty-url-submit",
        "Download",
        None,
        34.0,
        theme,
        |s: &mut VeyanceApp, tx: &mut Tx| s.submit_add_url(Some(tx)),
    );

    let mut card = col()
        .w_full()
        .max_w(540.0)
        .items_center()
        .gap(12.0)
        .child(icon(&icons::BRAND_MARK, 28.0).color(theme.accent))
        .child(
            text("No downloads")
                .font(TextStyle::new(18.0, 600.0).lh(24.0))
                .color(theme.fg)
                .align(Align::Center),
        )
        .child(
            text("Paste one or more HTTP/HTTPS links, or import or drop a .txt or .url file.")
                .font(TextStyle::new(13.0, 400.0).lh(19.0))
                .color(theme.fg_muted)
                .align(Align::Center)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .pt(8.0)
                .gap(8.0)
                .center_y()
                .child(url_input)
                .child(import_btn)
                .child(start_btn),
        );

    if let Some(err) = &app.add_form.error {
        card = card.child(
            row()
                .center_y()
                .gap(6.0)
                .child(icon(&icons::FAILED_ALERT, 13.0).color(theme.failed))
                .child(
                    text(err.clone())
                        .font(TextStyle::new(12.0, 500.0).lh(16.0))
                        .color(theme.failed),
                ),
        );
    }

    col()
        .key("empty-workspace")
        .w_full()
        .grow(1.0)
        .center()
        .padding(32.0)
        .on_secondary_press(|s: &mut VeyanceApp, press: PointerPress, tx: &mut Tx| {
            open_workspace_context_menu(s, press, tx);
        })
        .child(card)
}
