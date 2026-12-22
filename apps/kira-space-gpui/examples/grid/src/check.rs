//! `--check`: drives the grid through its own actions, without input devices, and exits 0 or 1.

// A check run: a closed window aborts it.
#![allow(clippy::expect_used)]

use std::time::Duration;

use gpui::{App, AsyncWindowContext, ClipboardItem, Entity, Window};
use gpui_component::input::Paste as InputPaste;

use crate::grid::{self, GridView, Table};
use crate::source::Cell;

const FRAME: Duration = Duration::from_millis(400);

pub(crate) fn run(view: Entity<GridView>, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            let failures = script(&view, cx).await;
            std::process::exit(i32::from(failures > 0));
        })
        .detach();
}

fn with_table<R>(
    view: &Entity<GridView>,
    cx: &mut AsyncWindowContext,
    f: impl FnOnce(&mut Table, &mut Window, &mut gpui::Context<Table>) -> R,
) -> R {
    cx.update(|window, cx| {
        let table = view.read(cx).table().clone();
        table.update(cx, |t, tcx| f(t, window, tcx))
    })
    .expect("window closed")
}

fn report(step: &str, ok: bool, detail: &str, failures: &mut u32) {
    if ok {
        println!("ok   {step}");
    } else {
        println!("FAIL {step}: {detail}");
        *failures += 1;
    }
}

async fn settle(cx: &mut AsyncWindowContext) {
    cx.background_executor().timer(FRAME).await;
}

async fn script(view: &Entity<GridView>, cx: &mut AsyncWindowContext) -> u32 {
    let mut failures = 0;
    settle(cx).await;

    // 1. Copy a 3x3 range with a NULL and a two-line cell through the Copy action.
    with_table(view, cx, |t, window, tcx| {
        t.delegate().focus.clone().focus(window, tcx);
        grid::select_range(t, (5, 6), (7, 8), tcx);
    });
    settle(cx).await;
    cx.update(|window, cx| window.dispatch_action(Box::new(grid::Copy), cx))
        .expect("window closed");
    let got = cx
        .update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()))
        .expect("window closed");
    let want = "\"first line 6\nsecond line 18\"\tvalue 6\t102\n\
                \"first line 7\nsecond line 21\"\t\t119\n\
                \"first line 8\nsecond line 24\"\tvalue 8\t136";
    report(
        "copy 3x3 range as TSV, NULL empty, two-line cell quoted",
        got.as_deref() == Some(want),
        &format!("clipboard {got:?}"),
        &mut failures,
    );

    // 2. Paste 3 lines x 2 columns, one quoted field with a line break and one empty field.
    cx.update(|_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(
            "p1\tq1\n\"r\nr2\"\ts\nt\t\n".to_owned(),
        ))
    })
    .expect("window closed");
    with_table(view, cx, |t, _, tcx| {
        grid::select_range(t, (10, 6), (10, 6), tcx)
    });
    settle(cx).await;
    cx.update(|window, cx| window.dispatch_action(Box::new(grid::Paste), cx))
        .expect("window closed");
    let cells = with_table(view, cx, |t, _, _| {
        [(10, 6), (10, 7), (11, 6), (11, 7), (12, 6), (12, 7)]
            .map(|(r, c)| t.delegate().value(r, c))
    });
    let want = [
        Cell::Text("p1".into()),
        Cell::Text("q1".into()),
        Cell::Text("r\nr2".into()),
        Cell::Text("s".into()),
        Cell::Text("t".into()),
        Cell::Null,
    ];
    report(
        "paste 3 lines x 2 columns with a quoted line break and an empty field",
        cells == want,
        &format!("{cells:?}"),
        &mut failures,
    );

    // 3. Paste two lines into the open editor; the cell keeps both lines.
    cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string("l1\nl2".to_owned())))
        .expect("window closed");
    with_table(view, cx, |t, window, tcx| {
        grid::select_cell(t, 20, 4, tcx);
        grid::start_edit(t, 20, 4, window, tcx);
    });
    settle(cx).await;
    cx.update(|window, cx| window.dispatch_action(Box::new(InputPaste), cx))
        .expect("window closed");
    settle(cx).await;
    let committed = with_table(view, cx, |t, window, tcx| {
        let open = t.delegate().is_editing();
        grid::commit_edit(t, window, tcx);
        (open, t.delegate().value(20, 4))
    });
    report(
        "paste two lines inside the editor keeps them in one cell",
        committed == (true, Cell::Text("l1\nl2".into())),
        &format!("{committed:?}"),
        &mut failures,
    );

    // 4. Open and leave a NULL cell unchanged: it stays NULL.
    let null_cell = with_table(view, cx, |t, window, tcx| {
        grid::select_cell(t, 6, 7, tcx);
        grid::start_edit(t, 6, 7, window, tcx);
        grid::commit_edit(t, window, tcx);
        t.delegate().value(6, 7)
    });
    report(
        "open and leave a NULL cell, still NULL",
        null_cell == Cell::Null,
        &format!("{null_cell:?}"),
        &mut failures,
    );

    // 5. The last row is reachable and ends up inside the visible range.
    let last = with_table(view, cx, |t, _, tcx| {
        let last = t.delegate().source.row_count() - 1;
        grid::select_cell(t, last, 0, tcx);
        last
    });
    settle(cx).await;
    settle(cx).await;
    let visible = with_table(view, cx, |t, _, _| t.visible_range().rows().clone());
    report(
        "select the last row, it is inside the visible range",
        visible.contains(&last),
        &format!("visible {visible:?}, last {last}"),
        &mut failures,
    );

    println!("{failures} failed");
    failures
}
