//! Shipping against real files: what a command and its settings name, and what never leaves.

use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use kira_svc_hosts::ship::{Error, Folders, Look, Plan, plan};

struct Disk;

impl Look for Disk {
    fn real(&self, path: &Path) -> Option<PathBuf> {
        fs::canonicalize(path).ok()
    }

    fn is_plain_file(&self, real: &Path) -> bool {
        fs::symlink_metadata(real).is_ok_and(|meta| meta.is_file())
    }

    fn bytes(&self, real: &Path) -> io::Result<Vec<u8>> {
        fs::read(real)
    }
}

const DIR: &str = "/kira/work/.kira/t1";

struct Machine {
    _root: tempfile::TempDir,
    temp: PathBuf,
    home: PathBuf,
    outside: PathBuf,
}

impl Machine {
    fn new() -> io::Result<Self> {
        let root = tempfile::tempdir()?;
        let real = fs::canonicalize(root.path())?;
        let [temp, home, outside] = ["temp", "home", "out side"].map(|name| real.join(name));
        for dir in [&temp, &home, &outside] {
            fs::create_dir(dir)?;
        }
        Ok(Self {
            _root: root,
            temp,
            home,
            outside,
        })
    }

    fn plan(&self, command: &str) -> Result<Plan, Error> {
        let roots = [self.temp.clone(), self.home.clone()];
        let folders = Folders {
            roots: &roots,
            kira_home: &self.home,
        };
        plan(command, DIR, &folders, &Disk)
    }
}

fn write(path: PathBuf, content: &str) -> String {
    let written = path
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| fs::write(&path, content));
    assert!(written.is_ok(), "{written:?}");
    path.display().to_string()
}

fn names(plan: &Plan) -> Vec<&str> {
    plan.copies.iter().map(|copy| &copy.name[9..]).collect()
}

#[test]
fn quoted_and_bare_paths_and_two_files_of_one_name() {
    let m = Machine::new().expect("machine");
    let a = write(m.temp.join("a/mcp.json"), "a");
    let b = write(m.home.join("b/mcp.json"), "b");
    let agent = write(m.outside.join("agent"), "bin");
    let got = m
        .plan(&format!("{agent} --one '{a}' --two {b} --again {a}"))
        .expect("plan");
    assert_eq!(names(&got), ["mcp.json", "mcp.json"]);
    let [one, two] = [&got.copies[0].name, &got.copies[1].name];
    assert_ne!(one, two);
    assert_eq!(
        got.command,
        format!("{agent} --one '{DIR}/{one}' --two '{DIR}/{two}' --again '{DIR}/{one}'")
    );
}

#[test]
fn settings_and_the_scripts_they_name() {
    let m = Machine::new().expect("machine");
    let script = write(m.temp.join("hook.sh"), "#!/bin/sh");
    let mcp = write(m.temp.join("mcp.json"), "{}");
    let settings = write(
        m.temp.join("settings.json"),
        &format!(r#"{{"hooks":[{{"command":"'{script}'"}}],"keep":"/usr/bin/env","n":5}}"#),
    );
    let got = m
        .plan(&format!("agent --settings '{settings}' --mcp {mcp}"))
        .expect("plan");
    assert_eq!(got.copies.len(), 3);
    assert_eq!(names(&got)[0], "hook.sh");
    let host_script = format!("{DIR}/{}", got.copies[0].name);
    assert_eq!(got.copies[1].name, "settings.json");
    let written: serde_json::Value =
        serde_json::from_slice(&got.copies[1].bytes).expect("settings");
    assert_eq!(
        written["hooks"][0]["command"],
        format!("sh '{host_script}'")
    );
    assert_eq!(written["keep"], "/usr/bin/env");
    assert_eq!(written["n"], 5);
    let host_mcp = format!("{DIR}/{}", got.copies[2].name);
    assert_eq!(
        got.command,
        format!("agent --settings '{DIR}/settings.json' --mcp '{host_mcp}'")
    );
}

/// The document the hooks write: the shim as each hook's command, and with `statusline` after it
/// as the status line's.
#[test]
fn a_status_line_command_keeps_its_words() {
    let m = Machine::new().expect("machine");
    let shim = write(m.temp.join("hook shim.sh"), "#!/bin/sh");
    let settings = write(
        m.temp.join("settings.json"),
        &serde_json::json!({
            "hooks": {"Stop": [{"hooks": [
                {"type": "command", "command": format!("'{shim}'"), "timeout": 5}
            ]}]},
            "statusLine": {"type": "command", "command": format!("'{shim}' statusline")},
        })
        .to_string(),
    );
    let got = m
        .plan(&format!("agent --settings '{settings}'"))
        .expect("plan");
    assert_eq!(got.copies.len(), 2);
    assert_eq!(names(&got)[0], "hook shim.sh");
    assert_eq!(got.copies[1].name, "settings.json");
    let host = format!("sh '{DIR}/{}'", got.copies[0].name);
    let written: serde_json::Value =
        serde_json::from_slice(&got.copies[1].bytes).expect("settings");
    assert_eq!(written["hooks"]["Stop"][0]["hooks"][0]["command"], host);
    assert_eq!(
        written["statusLine"]["command"],
        format!("{host} statusline")
    );
}

#[test]
fn nothing_outside_the_folders_leaves() {
    let m = Machine::new().expect("machine");
    let secret = write(m.outside.join("id"), "private");
    let link = m.temp.join("innocent");
    symlink(&secret, &link).expect("link");
    let folder = m.temp.join("folder");
    symlink(&m.outside, &folder).expect("link");
    let database = write(m.home.join("kira.db"), "rows");
    let copies = [
        write(m.home.join("kira.db-wal"), "rows"),
        write(m.home.join("kira.db.bak"), "rows"),
        write(m.home.join("app.lock"), ""),
        write(m.home.join("secret.key"), "k"),
        write(m.home.join("backups/1/notes.txt"), "rows"),
        write(m.temp.join("copy"), "SQLite format 3\0rows"),
        write(m.temp.join("real.db"), "SQLite format 3\0"),
    ];
    let renamed = m.temp.join("config.json");
    symlink(&database, &renamed).expect("link");
    let command = format!(
        "agent {} {}/id {database} {} {}",
        link.display(),
        folder.display(),
        renamed.display(),
        copies.join(" ")
    );
    let got = m.plan(&command).expect("plan");
    assert_eq!(got.copies, []);
    assert_eq!(got.command, command);

    for refused in [database, link.display().to_string(), secret] {
        let got = m.plan(&format!("agent --settings '{refused}'"));
        assert_eq!(got.err(), Some(Error::SettingsRefused));
    }
}

#[test]
fn a_command_without_files() {
    let machine = Machine::new().expect("machine");
    let got = machine.plan("agent --print 'hi /nowhere'").expect("plan");
    assert_eq!(got.copies, []);
    assert_eq!(got.command, "agent --print 'hi /nowhere'");
}
