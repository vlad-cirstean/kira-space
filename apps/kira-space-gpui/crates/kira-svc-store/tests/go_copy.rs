//! The Go core embeds its own copy of the SQL files, which Go cannot read from this folder. Both
//! copies stay equal until the core goes.

#[cfg(test)]
mod cases {
    use std::collections::BTreeMap;
    use std::path::Path;

    fn sql_files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "sql"))
            .map(|path| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read(path).unwrap())
            })
            .collect()
    }

    #[test]
    fn the_go_copy_is_equal() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let go = here.join("../../../kira-space/internal");
        for (ours, theirs) in [
            ("migrations/kira", "storage/migrations"),
            ("migrations/review", "gitreview/migrations"),
            ("tests/testdata", "storage/testdata"),
        ] {
            let (ours, theirs) = (sql_files(&here.join(ours)), sql_files(&go.join(theirs)));
            assert!(!ours.is_empty());
            assert_eq!(ours, theirs);
        }
    }
}
