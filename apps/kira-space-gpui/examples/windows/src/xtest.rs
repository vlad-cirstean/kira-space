//! `--send-chord`: a separate process that owns an X window, focuses it and types Ctrl+Shift+K
//! through XTEST, so the shortcut arrives while another application has the keyboard.

use std::time::Duration;

use anyhow::Result;
use harness::xtest::{CONTROL_L, SHIFT_L, Xtest};
use x11rb::COPY_DEPTH_FROM_PARENT;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, InputFocus, WindowClass};
use x11rb::wrapper::ConnectionExt as _;

const K: u32 = 0x006b;

pub(crate) fn send_chord() -> Result<()> {
    let x = Xtest::connect()?;
    let keys = [
        x.keycode(CONTROL_L)?.0,
        x.keycode(SHIFT_L)?.0,
        x.keycode(K)?.0,
    ];
    let (conn, root) = (&x.conn, x.root);

    let window = conn.generate_id()?;
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        64,
        64,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new(),
    )?;
    conn.map_window(window)?;
    conn.sync()?;
    conn.set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)?;
    conn.sync()?;
    let focused = conn.get_input_focus()?.reply()?.focus;
    anyhow::ensure!(focused == window, "the helper window did not get the focus");

    for code in keys {
        x.key(code, true)?;
    }
    for code in keys.into_iter().rev() {
        x.key(code, false)?;
    }
    conn.sync()?;
    std::thread::sleep(Duration::from_millis(300));
    conn.destroy_window(window)?;
    conn.sync()?;
    println!("sent with focus on window {window:#x}");
    Ok(())
}
