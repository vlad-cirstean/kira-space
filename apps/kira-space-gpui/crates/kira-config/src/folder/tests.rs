use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use kira_files::{Service, TempDir, WriteOptions};

use crate::{ConfigError, Decode, Folder, FolderOptions, Problem, Projection, ProjectionError};

#[derive(Clone, Default)]
struct Memory(Arc<Mutex<HashMap<String, String>>>);

impl Projection for Memory {
    fn snapshot(&self) -> Result<HashMap<String, String>, ProjectionError> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn record(&self, file: &str, value: &str, _: i64) -> Result<(), ProjectionError> {
        self.0
            .lock()
            .unwrap()
            .insert(file.to_owned(), value.to_owned());
        Ok(())
    }

    fn forget(&self, file: &str) -> Result<(), ProjectionError> {
        self.0.lock().unwrap().remove(file);
        Ok(())
    }
}

fn problem(line: i64, message: &str) -> Problem {
    Problem {
        line,
        col: 0,
        path: String::new(),
        message: message.to_owned(),
    }
}

fn decode(_: &str, text: &[u8]) -> Result<String, Problem> {
    let text = String::from_utf8_lossy(text).into_owned();
    if text.contains("broken") {
        Err(problem(3, "broken"))
    } else if text.contains("reject") {
        Err(problem(1, "rejected"))
    } else {
        Ok(text)
    }
}

struct Setup {
    folder: Folder<String>,
    path: PathBuf,
    projection: Memory,
    _dir: TempDir,
}

fn write(path: &std::path::Path, text: &[u8]) {
    Service::host()
        .write(path, text, &WriteOptions::default())
        .unwrap();
}

fn setup(text: &str) -> Setup {
    let dir = Service::host().temp_dir(None, "folder-*").unwrap();
    let path = dir.path().join("a.yaml");
    if !text.is_empty() {
        write(&path, text.as_bytes());
    }
    let projection = Memory::default();
    let folder = Folder::new(FolderOptions {
        dir: dir.path().to_path_buf(),
        ext: ".yaml".to_owned(),
        name: None,
        decode: Box::new(decode),
        projection: Box::new(projection.clone()),
        now: Box::new(|| 1),
    });
    Setup {
        folder,
        path,
        projection,
        _dir: dir,
    }
}

fn text(setup: &Setup) -> String {
    String::from_utf8(Service::host().read(&setup.path, 0).unwrap().0).unwrap()
}

fn append(add: &'static str) -> impl FnMut(&[u8]) -> Result<Vec<u8>, ConfigError> {
    move |source| Ok([source, add.as_bytes()].concat())
}

#[test]
fn edit_saves_the_result() {
    let s = setup("a\n");
    let entry = s.folder.edit("a.yaml", append("b\n"), None).unwrap();
    assert!(entry.problem.is_none());
    assert_eq!(text(&s), "a\nb\n");
}

#[test]
fn edit_refuses_a_broken_file_and_a_breaking_result() {
    let s = setup("broken\n");
    let error = s.folder.edit("a.yaml", append("b\n"), None).unwrap_err();
    assert!(matches!(error, ConfigError::Broken { line: 3, .. }));
    assert_eq!(text(&s), "broken\n");

    let s = setup("a\n");
    let error = s
        .folder
        .edit("a.yaml", append("reject\n"), None)
        .unwrap_err();
    assert!(matches!(error, ConfigError::EditBreaks(p) if p.message == "rejected"));
    assert_eq!(text(&s), "a\n");

    let custom = |_: &str, _: &[u8]| -> Result<String, Problem> { Err(problem(0, "custom")) };
    let check: &dyn Decode<String> = &custom;
    let error = s
        .folder
        .edit("a.yaml", append("b\n"), Some(check))
        .unwrap_err();
    assert!(matches!(error, ConfigError::EditBreaks(p) if p.message == "custom"));
    assert_eq!(text(&s), "a\n");
}

#[test]
fn edit_retries_one_conflict() {
    let s = setup("a\n");
    let calls = Cell::new(0);
    let change = |source: &[u8]| {
        calls.set(calls.get() + 1);
        if calls.get() == 1 {
            write(&s.path, b"a\nx\n");
        }
        Ok([source, b"b\n".as_slice()].concat())
    };
    s.folder.edit("a.yaml", change, None).unwrap();
    assert_eq!((calls.get(), text(&s).as_str()), (2, "a\nx\nb\n"));

    let calls = Cell::new(0);
    let change = |source: &[u8]| {
        calls.set(calls.get() + 1);
        write(&s.path, &[source, b"x\n".as_slice()].concat());
        Ok([source, b"b\n".as_slice()].concat())
    };
    let error = s.folder.edit("a.yaml", change, None).unwrap_err();
    assert!(matches!(error, ConfigError::Conflict));
    assert_eq!(calls.get(), 2);
}

#[test]
fn edit_needs_a_file() {
    let s = setup("");
    let error = s.folder.edit("a.yaml", append("b\n"), None).unwrap_err();
    assert!(matches!(error, ConfigError::NotFound(_)));
}

#[test]
fn an_invalid_file_keeps_its_last_good_value() {
    let s = setup("a\n");
    assert_eq!(s.folder.list()[0].value.as_deref(), Some("a\n"));
    write(&s.path, b"broken\n");
    let entry = &s.folder.list()[0];
    assert_eq!(entry.value.as_deref(), Some("a\n"));
    assert_eq!(entry.problem.as_ref().map(|p| p.line), Some(3));
    let view = s.folder.view("a.yaml").unwrap();
    assert!(view.last_good && view.editable);
    assert_eq!(view.text, "broken\n");

    Service::host().remove(&s.path).unwrap();
    assert!(s.folder.list().is_empty());
    assert!(s.projection.0.lock().unwrap().is_empty());
}

#[test]
fn save_checks_its_base() {
    let s = setup("a\n");
    let error = s.folder.save("a.yaml", "stale", b"b\n").unwrap_err();
    assert!(matches!(error, ConfigError::Conflict));
    let (_, hash) = s.folder.read("a.yaml").unwrap();
    assert!(
        s.folder
            .save("a.yaml", &hash, b"broken\n")
            .unwrap()
            .problem
            .is_some()
    );
    assert!(matches!(
        s.folder.save("../a.yaml", "", b"b\n"),
        Err(ConfigError::Invalid(_))
    ));
}
