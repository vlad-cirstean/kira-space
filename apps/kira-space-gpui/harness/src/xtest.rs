//! X input as a user's: XTEST events for the focused window and under the pointer, and the close
//! request a window manager sends. X11 only.

use anyhow::{Context as _, Result};
use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{
    AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ClientMessageEvent, ConnectionExt as _,
    EventMask, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

pub const SHIFT_L: u32 = 0xffe1;
pub const CONTROL_L: u32 = 0xffe3;
pub const ALT_L: u32 = 0xffe9;
pub const SUPER_L: u32 = 0xffeb;

pub struct Xtest {
    pub conn: RustConnection,
    pub root: u32,
    first: u8,
    per: usize,
    keysyms: Vec<u32>,
}

impl Xtest {
    pub fn connect() -> Result<Self> {
        let (conn, screen) = x11rb::connect(None).context("no X display")?;
        let setup = conn.setup();
        let root = setup.roots[screen].root;
        let first = setup.min_keycode;
        let count = setup.max_keycode - first + 1;
        let map = conn.get_keyboard_mapping(first, count)?.reply()?;
        Ok(Self {
            root,
            first,
            per: map.keysyms_per_keycode as usize,
            keysyms: map.keysyms,
            conn,
        })
    }

    /// The key that types `keysym`, and whether Shift must be held for it.
    pub fn keycode(&self, keysym: u32) -> Result<(u8, bool)> {
        for column in 0..self.per.min(2) {
            let found = self
                .keysyms
                .chunks(self.per)
                .position(|syms| syms[column] == keysym);
            if let Some(index) = found {
                return Ok((self.first + index as u8, column == 1));
            }
        }
        anyhow::bail!("no key for keysym {keysym:#x}")
    }

    fn fake(&self, event: u8, detail: u8, x: i16, y: i16) -> Result<()> {
        self.conn
            .xtest_fake_input(event, detail, 0, self.root, x, y, 0)?;
        self.conn.sync()?;
        Ok(())
    }

    pub fn key(&self, code: u8, down: bool) -> Result<()> {
        let event = if down {
            KEY_PRESS_EVENT
        } else {
            KEY_RELEASE_EVENT
        };
        self.fake(event, code, 0, 0)
    }

    /// Moves the pointer to `(x, y)` of the screen.
    pub fn motion(&self, x: i16, y: i16) -> Result<()> {
        self.fake(MOTION_NOTIFY_EVENT, 0, x, y)
    }

    /// X numbers: 1 left, 2 middle, 3 right, 4 to 7 the wheel.
    pub fn button(&self, button: u8, down: bool) -> Result<()> {
        let event = if down {
            BUTTON_PRESS_EVENT
        } else {
            BUTTON_RELEASE_EVENT
        };
        self.fake(event, button, 0, 0)
    }

    /// Where `window`'s own area starts on the screen.
    pub fn origin(&self, window: u32) -> Result<(i16, i16)> {
        let at = self
            .conn
            .translate_coordinates(window, self.root, 0, 0)?
            .reply()?;
        Ok((at.dst_x, at.dst_y))
    }

    fn atom(&self, name: &str) -> Result<u32> {
        Ok(self.conn.intern_atom(false, name.as_bytes())?.reply()?.atom)
    }

    pub fn title(&self, window: u32) -> Result<String> {
        let (name, utf8) = (self.atom("_NET_WM_NAME")?, self.atom("UTF8_STRING")?);
        let reply = self
            .conn
            .get_property(false, window, name, utf8, 0, 1024)?
            .reply()?;
        let value = if reply.value.is_empty() {
            self.conn
                .get_property(false, window, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 1024)?
                .reply()?
                .value
        } else {
            reply.value
        };
        Ok(String::from_utf8_lossy(&value).into_owned())
    }

    /// Whether the window manager shows the window nowhere: minimised.
    pub fn hidden(&self, window: u32) -> Result<bool> {
        let (state, hidden) = (
            self.atom("_NET_WM_STATE")?,
            self.atom("_NET_WM_STATE_HIDDEN")?,
        );
        let reply = self
            .conn
            .get_property(false, window, state, AtomEnum::ATOM, 0, 64)?
            .reply()?;
        Ok(reply
            .value32()
            .is_some_and(|mut atoms| atoms.any(|atom| atom == hidden)))
    }

    /// What a title bar's close button sends.
    pub fn close(&self, window: u32) -> Result<()> {
        let protocols = self.atom("WM_PROTOCOLS")?;
        let delete = self.atom("WM_DELETE_WINDOW")?;
        let message = ClientMessageEvent::new(32, window, protocols, [delete, 0, 0, 0, 0]);
        self.conn
            .send_event(false, window, EventMask::NO_EVENT, message)?;
        self.conn.sync()?;
        Ok(())
    }
}
