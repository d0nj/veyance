mod empty;
mod row;

use std::borrow::Cow;
use std::rc::Rc;

use rune::{El, PointerPress, ScrollSpec, Tx, col, el};
use rune_kit::scroll_bar;

use crate::state::VeyanceApp;
use crate::theme::VeyanceTheme;
use crate::ui::context_menu::open_workspace_context_menu;

pub(super) const ROW_HEIGHT: f32 = 88.0;

pub fn download_list(app: &VeyanceApp, theme: &Rc<VeyanceTheme>) -> El {
    let indices = app.filtered_indices();
    if indices.is_empty() {
        return empty::empty_state(app, theme);
    }

    let visible_indices: Rc<Vec<usize>> = Rc::new(indices);
    let count = visible_indices.len();
    let idx_for_key = visible_indices.clone();
    let idx_for_row = visible_indices;
    let theme_for_row = theme.clone();

    let rows = col().key("download-rows").w_full().virtual_rows(
        count,
        ROW_HEIGHT,
        move |s: &VeyanceApp, pos| {
            let i = idx_for_key[pos];
            match s.snapshot.downloads.get(i) {
                Some(rec) => Cow::Owned(format!("dl-{}", rec.id)),
                None => Cow::Owned(format!("dl-missing-{pos}")),
            }
        },
        move |s: &VeyanceApp, pos| {
            let i = idx_for_row[pos];
            if let Some(rec) = s.snapshot.downloads.get(i) {
                let confirm_delete = s
                    .confirm_delete
                    .filter(|(cid, _)| *cid == rec.id)
                    .map(|(_, disk)| disk);
                row::download_row(
                    rec,
                    s.selected_id == Some(rec.id),
                    confirm_delete,
                    &theme_for_row,
                )
            } else {
                el().h(0.0)
            }
        },
    );

    let viewport = col()
        .key("downloads-scroll")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .on_secondary_press(|s: &mut VeyanceApp, press: PointerPress, tx: &mut Tx| {
            open_workspace_context_menu(s, press, tx);
        })
        .child(rows);

    scroll_bar(
        &theme.kit,
        "downloads-scroll",
        "downloads-scrollbar",
        viewport,
    )
    .grow(1.0)
    .w_full()
    .min_h(0.0)
}
