//! smux version 2 wire format: an 8 byte little endian header, then the payload.

use bytes::{BufMut, BytesMut};

pub const VERSION: u8 = 2;
pub const HEADER: usize = 8;
/// Payload of `Upd`: consumed bytes, then the window.
pub const UPD_LEN: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    Syn = 0,
    Fin = 1,
    Psh = 2,
    Nop = 3,
    Upd = 4,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    pub command: Command,
    pub length: u16,
    pub stream: u32,
}

/// Why a header ends the session: the same cases the Go library refuses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused(pub &'static str);

impl Header {
    pub fn decode(b: [u8; HEADER]) -> Result<Header, Refused> {
        if b[0] != VERSION {
            return Err(Refused("wrong protocol version"));
        }
        let command = match b[1] {
            0 => Command::Syn,
            1 => Command::Fin,
            2 => Command::Psh,
            3 => Command::Nop,
            4 => Command::Upd,
            _ => return Err(Refused("unknown command")),
        };
        let length = u16::from_le_bytes([b[2], b[3]]);
        let bad = match command {
            Command::Syn | Command::Fin | Command::Nop => length != 0,
            Command::Upd => usize::from(length) != UPD_LEN,
            Command::Psh => false,
        };
        if bad {
            return Err(Refused("length does not fit the command"));
        }
        let stream = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        Ok(Header {
            command,
            length,
            stream,
        })
    }
}

pub fn put(out: &mut BytesMut, command: Command, stream: u32, payload: &[u8]) {
    debug_assert!(payload.len() <= usize::from(u16::MAX));
    out.put_u8(VERSION);
    out.put_u8(command as u8);
    out.put_u16_le(payload.len() as u16);
    out.put_u32_le(stream);
    out.put_slice(payload);
}

pub fn put_update(out: &mut BytesMut, stream: u32, consumed: u32, window: u32) {
    let mut payload = [0u8; UPD_LEN];
    payload[..4].copy_from_slice(&consumed.to_le_bytes());
    payload[4..].copy_from_slice(&window.to_le_bytes());
    put(out, Command::Upd, stream, &payload);
}
