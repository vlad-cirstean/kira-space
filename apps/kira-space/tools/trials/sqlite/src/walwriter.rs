//! Commits rows, says so, then waits to be killed with the WAL not checkpointed.

use std::io::Write as _;

fn main() {
    let path = std::env::args().nth(1).expect("database path");
    let db = trial_sqlite::open(path.as_ref()).expect("open");
    trial_sqlite::write(&db, "walkill", 50).expect("write");
    println!("committed");
    std::io::stdout().flush().expect("flush");
    std::thread::sleep(std::time::Duration::from_secs(3600));
}
