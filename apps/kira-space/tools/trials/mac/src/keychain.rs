//! Reading a generic password item. Nothing here adds, changes or removes one.

use std::sync::mpsc;
use std::time::Duration;

use security_framework::os::macos::keychain::SecKeychain;
use security_framework::passwords::{PasswordOptions, generic_password};

use crate::{Key, ReadError};

/// One query, so at most one prompt.
pub fn read(service: &str, account: &str) -> Result<Key, ReadError> {
    let options = PasswordOptions::new_generic_password(service, account);
    let mut bytes = generic_password(options).map_err(|e| ReadError::from_status(e.code()))?;
    let key = Key::new(&bytes);
    bytes.fill(0);
    key
}

/// `read` with prompts switched off and a time limit, for a run with nobody at the screen. `None`
/// means no answer in time.
pub fn read_unattended(
    service: &'static str,
    account: &'static str,
    limit: Duration,
) -> Option<Result<Key, ReadError>> {
    let (send, answer) = mpsc::channel();
    std::thread::spawn(move || {
        let result = SecKeychain::disable_user_interaction()
            .map_err(|e| ReadError::from_status(e.code()))
            .and_then(|_no_prompts| read(service, account));
        let _ = send.send(result);
    });
    answer.recv_timeout(limit).ok()
}
