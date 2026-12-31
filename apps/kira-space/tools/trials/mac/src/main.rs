//! `Kira Trial.app`. `kira-trial check` runs what needs nobody at the screen.

#[cfg(target_os = "macos")]
mod app;

#[cfg(target_os = "macos")]
fn main() {
    if std::env::args().nth(1).as_deref() == Some("check") {
        use std::time::Duration;
        use trial_mac::{TRIAL_ACCOUNT, TRIAL_SERVICE, keychain, touchid};
        println!("touch id can be asked for: {:?}", touchid::can_evaluate());
        let read = keychain::read_unattended(TRIAL_SERVICE, TRIAL_ACCOUNT, Duration::from_secs(30));
        match read {
            Some(Ok(_)) => println!("test item: read, {} bytes", trial_mac::KEY_LEN),
            Some(Err(e)) => println!("test item: {e}"),
            None => println!("test item: no answer in 30 s"),
        }
        return;
    }
    app::run();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("macOS only");
    std::process::exit(2);
}
