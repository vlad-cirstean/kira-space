//! Kira Space, the desktop app: it starts its backend and shows the windows the backend opens.

use std::process::ExitCode;
use std::sync::atomic::Ordering;

use kira_app::desktop::{self, Desktop, VERSION};

fn main() -> ExitCode {
    if let Some(code) = kira_assembly::run_helper(std::env::args_os()) {
        return code;
    }
    let data_dir = desktop::data_dir(std::env::args_os().skip(1));
    let desktop = match Desktop::launch(VERSION, None, &data_dir) {
        Ok(desktop) => desktop,
        Err(failure) => {
            let title = kira_i18n::messages::boot_failure_title("Kira Space");
            eprintln!("{title}: {}", failure.message);
            let code = failure.code;
            desktop::show_failure(failure);
            return ExitCode::from(code);
        }
    };
    let code = desktop.exit_code();
    desktop
        .application()
        .run(move |cx| desktop.boot(cx, |_, _| {}));
    ExitCode::from(code.load(Ordering::SeqCst))
}
