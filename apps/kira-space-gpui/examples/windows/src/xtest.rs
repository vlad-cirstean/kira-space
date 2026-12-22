//! `--send-chord`: a separate process that owns an X window, focuses it and types Ctrl+Shift+K
//! through XTEST, so the shortcut arrives while another application has the keyboard.

use std::time::Duration;

use anyhow::{Context as _, Result};
use x11rb::COPY_DEPTH_FROM_PARENT;
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    ConnectionExt as _, CreateWindowAux, InputFocus, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
    WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::wrapper::ConnectionExt as _;

const CONTROL_L: u32 = 0xffe3;
const SHIFT_L: u32 = 0xffe1;
const K: u32 = 0x006b;

pub(crate) fn send_chord() -> Result<()> {
    let (conn, screen) = x11rb::connect(None).context("no X display")?;
    let setup = conn.setup();
    let root = setup.roots[screen].root;
    let count = setup.max_keycode - setup.min_keycode + 1;
    let map = conn
        .get_keyboard_mapping(setup.min_keycode, count)?
        .reply()?;
    let per = map.keysyms_per_keycode as usize;
    let keycode = |keysym: u32| {
        map.keysyms
            .chunks(per)
            .position(|syms| syms.contains(&keysym))
            .map(|i| setup.min_keycode + i as u8)
            .with_context(|| format!("no key for keysym {keysym:#x}"))
    };
    let keys = [keycode(CONTROL_L)?, keycode(SHIFT_L)?, keycode(K)?];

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

    let fake = |event: u8, code: u8| conn.xtest_fake_input(event, code, 0, root, 0, 0, 0);
    for code in keys {
        fake(KEY_PRESS_EVENT, code)?;
    }
    for code in keys.into_iter().rev() {
        fake(KEY_RELEASE_EVENT, code)?;
    }
    conn.sync()?;
    std::thread::sleep(Duration::from_millis(300));
    conn.destroy_window(window)?;
    conn.sync()?;
    println!("sent with focus on window {window:#x}");
    Ok(())
}
