//! The storage key the data program holds, as a run with a real one meets it.

#[cfg(test)]
mod common;
#[cfg(test)]
#[path = "common/data.rs"]
mod data;

// Linux only: the harness finds the programs' processes through `/proc/<pid>/environ`.
#[cfg(test)]
#[cfg(target_os = "linux")]
mod cases {
    use std::fs;
    use std::io::{Read as _, Write as _};
    use std::net::{TcpListener, TcpStream};
    use std::path::Path;
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD;
    use kira_backend::Backend;
    use kira_backend::fake::FakeHost;
    use kira_backend::testkit::{Home, TestResult, shared};
    use kira_wire::hostcall::{ConfirmResult, DIALOG_CONFIRM_NEW_KEY};
    use rusqlite::Connection;
    use serde_json::json;

    use crate::common::ask;
    use crate::data::{app, key_file};

    use futures_util as _;
    use jiff as _;
    use kira_assembly as _;
    use kira_base as _;
    use kira_service as _;
    use rustix as _;
    use serde as _;
    use serde_path_to_error as _;
    use signal_hook as _;
    use tracing as _;

    const OLD: &str = "sealed with a key that is gone";

    fn shell(confirmed: bool) -> Arc<FakeHost> {
        let host = Arc::new(FakeHost::default());
        host.on(DIALOG_CONFIRM_NEW_KEY, move |_| {
            Ok(ConfirmResult { confirmed })
        });
        host
    }

    fn questions(host: &FakeHost) -> usize {
        host.calls()
            .iter()
            .filter(|call| call.method == DIALOG_CONFIRM_NEW_KEY.name())
            .count()
    }

    /// Whether the data program was started with a store.
    fn available(backend: &Arc<dyn Backend>) -> bool {
        let status = ask(backend, "ConnectionsService.SecretsStatus", json!([])).unwrap();
        status["available"].as_bool().unwrap()
    }

    fn old_value(core: &Path) -> String {
        Connection::open(core)
            .unwrap()
            .query_row("SELECT value FROM secret_values", [], |row| row.get(0))
            .unwrap()
    }

    /// A server that asks for the password in clear text, reports it and hangs up.
    fn server() -> (u16, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (said, heard) = mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if let Some(password) = stream.ok().and_then(password_of) {
                    said.send(password).ok();
                }
            }
        });
        (port, heard)
    }

    fn password_of(mut stream: TcpStream) -> Option<String> {
        let mut message = |typed: usize| -> Option<Vec<u8>> {
            let mut head = vec![0; typed + 4];
            stream.read_exact(&mut head).ok()?;
            let length = u32::from_be_bytes(head[typed..].try_into().ok()?);
            let mut body = vec![0; usize::try_from(length).ok()?.checked_sub(4)?];
            stream.read_exact(&mut body).ok()?;
            // A request for TLS is refused, and the startup message follows.
            if typed == 0 && body == 80_877_103_u32.to_be_bytes() {
                stream.write_all(b"N").ok()?;
                return Some(Vec::new());
            }
            if typed == 0 {
                stream.write_all(b"R\0\0\0\x08\0\0\0\x03").ok()?;
            }
            Some(body)
        };
        while message(0)?.is_empty() {}
        let mut password = message(1)?;
        password.pop();
        String::from_utf8(password).ok()
    }

    /// The password the data program sends for the connection `id`.
    fn sent(backend: &Arc<dyn Backend>, id: &str, heard: &mpsc::Receiver<String>) -> String {
        ask(backend, "ConnectionsService.Test", json!([{ "id": id }])).unwrap();
        heard.recv_timeout(Duration::from_secs(10)).unwrap()
    }

    /// Every file below `folder`, as text.
    fn logs(folder: &Path) -> String {
        let mut said = String::new();
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            said.push_str(&String::from_utf8_lossy(&fs::read(path).unwrap()));
        }
        said
    }

    #[test]
    fn a_lost_key_is_replaced_only_once_the_user_chose_it() -> TestResult {
        let _machine = shared();
        let home = Home::new()?;
        let core = home.root.join("space/kira.db");
        let first = app(&home, shell(false))?;
        assert!(available(&first));
        first.shutdown();
        fs::remove_file(key_file(&home))?;
        Connection::open(&core)?.execute(
            "INSERT INTO secret_values VALUES ('test', 'test', 'test', ?1, 0)",
            [OLD],
        )?;

        let refusing = shell(false);
        let refused = app(&home, refusing.clone())?;
        assert!(!available(&refused));
        assert_eq!(
            ask(&refused, "ConnectionsService.List", json!([])),
            Ok(json!([]))
        );
        assert_eq!(questions(&refusing), 1);
        assert!(!key_file(&home).exists());
        refused.shutdown();

        let choosing = shell(true);
        let chosen = app(&home, choosing.clone())?;
        assert!(available(&chosen));
        assert_eq!(questions(&choosing), 1);
        let (port, heard) = server();
        let connection = json!([{
            "name": "fixture", "kind": "postgres", "color": "blue", "mode": "fields",
            "host": "127.0.0.1", "port": port, "database": "db", "username": "someone",
            "password": "new secret", "options": {},
            "mcpReadMode": "deny", "mcpWriteMode": "deny", "mcpDdlMode": "deny",
        }]);
        let created = ask(&chosen, "ConnectionsService.Create", connection).unwrap();
        let id = created["id"].as_str().unwrap().to_owned();
        assert_eq!(sent(&chosen, &id, &heard), "new secret");
        chosen.shutdown();

        let silent = shell(true);
        let again = app(&home, silent.clone())?;
        assert_eq!(sent(&again, &id, &heard), "new secret");
        assert_eq!(questions(&silent), 0);
        again.shutdown();

        assert_eq!(old_value(&core), OLD);
        let key = fs::read(key_file(&home))?;
        let said = logs(&home.root.join("space/logs"));
        assert!(!said.is_empty());
        let hex: String = key.iter().map(|byte| format!("{byte:02x}")).collect();
        let text = String::from_utf8(key.clone())?;
        for form in [STANDARD.encode(&key), hex, text] {
            assert!(!said.contains(&form), "a log file holds the key");
        }
        Ok(())
    }
}
