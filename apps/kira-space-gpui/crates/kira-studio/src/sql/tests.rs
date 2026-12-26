//! The web's split, token, lint and keyword vectors.

use super::*;

fn with(edit: impl FnOnce(&mut LexOptions)) -> LexOptions {
    let mut options = LexOptions::default();
    edit(&mut options);
    options
}

fn texts(source: &str, options: &LexOptions) -> Vec<String> {
    split_statements(source, options)
        .into_iter()
        .map(|s| s.text)
        .collect()
}

#[test]
fn split_lexical_regimes() {
    let plain = LexOptions::default();
    let ordinary = with(|o| o.backslash_escapes = false);
    for (source, options, expected) in [
        (
            "SELECT 'a;b'; SELECT 2",
            plain,
            vec!["SELECT 'a;b'", "SELECT 2"],
        ),
        (
            "SELECT 'it''s; still one'; SELECT 2",
            plain,
            vec!["SELECT 'it''s; still one'", "SELECT 2"],
        ),
        (
            "SELECT '\\'; still one'; SELECT 2",
            plain,
            vec!["SELECT '\\'; still one'", "SELECT 2"],
        ),
        (
            "SELECT 'foo\\'; SELECT 2",
            ordinary,
            vec!["SELECT 'foo\\'", "SELECT 2"],
        ),
        (
            "SELECT 1; -- comment; not a boundary\nSELECT 2;",
            plain,
            vec!["SELECT 1", "-- comment; not a boundary\nSELECT 2"],
        ),
        (
            "SELECT /* a; b */ 1; SELECT 2",
            plain,
            vec!["SELECT /* a; b */ 1", "SELECT 2"],
        ),
        (
            "SELECT 1; /* never closes; SELECT 2",
            plain,
            vec!["SELECT 1", "/* never closes; SELECT 2"],
        ),
        (
            "SELECT $$ never closes; SELECT 2",
            plain,
            vec!["SELECT $$ never closes; SELECT 2"],
        ),
        (
            "SELECT a$b$c FROM t; SELECT 2",
            with(|o| o.dollar_quoting = false),
            vec!["SELECT a$b$c FROM t", "SELECT 2"],
        ),
        (
            "SELECT `a;b` FROM t; SELECT 2",
            plain,
            vec!["SELECT `a;b` FROM t", "SELECT 2"],
        ),
        (
            "SELECT \"a;b\" FROM t; SELECT 2",
            plain,
            vec!["SELECT \"a;b\" FROM t", "SELECT 2"],
        ),
        (";;  ;\n", plain, vec![]),
        ("", plain, vec![]),
        (
            "SELECT 1; -- a\nSELECT 2 # a; b\nWHERE x; SELECT 3",
            with(|o| o.hash_comments = true),
            vec!["SELECT 1", "-- a\nSELECT 2 # a; b\nWHERE x", "SELECT 3"],
        ),
        (
            "SELECT 1 # 2; SELECT 3",
            plain,
            vec!["SELECT 1 # 2", "SELECT 3"],
        ),
        (
            "db.t.find({}); // a; b\ndb.t.find({})",
            with(|o| o.slash_comments = true),
            vec!["db.t.find({})", "// a; b\ndb.t.find({})"],
        ),
        (
            "SELECT /* a /* b; c */ d */ 1; SELECT 2",
            with(|o| o.nested_block_comments = true),
            vec!["SELECT /* a /* b; c */ d */ 1", "SELECT 2"],
        ),
        (
            "SELECT /* a /* b */ c */ 1; SELECT 2",
            plain,
            vec!["SELECT /* a /* b */ c */ 1", "SELECT 2"],
        ),
        (
            "SELECT [a;b], [c ]] d] FROM t; SELECT 2",
            with(|o| o.bracket_identifiers = true),
            vec!["SELECT [a;b], [c ]] d] FROM t", "SELECT 2"],
        ),
        ("SELECT [a;b]", plain, vec!["SELECT [a", "b]"]),
        (
            "SELECT E'a\\'; still one'; SELECT 2",
            with(|o| {
                o.backslash_escapes = false;
                o.postgres_escape_strings = true;
            }),
            vec!["SELECT E'a\\'; still one'", "SELECT 2"],
        ),
        (
            "SELECT 'a\\'; still one'; SELECT 2",
            with(|o| {
                o.backslash_escapes = false;
                o.postgres_escape_strings = true;
            }),
            vec!["SELECT 'a\\'", "still one'; SELECT 2"],
        ),
        (
            "SELECT 'é;\\é'; SELECT 'ü'",
            plain,
            vec!["SELECT 'é;\\é'", "SELECT 'ü'"],
        ),
    ] {
        assert_eq!(texts(source, &options), expected, "{source:?}");
    }
    assert_eq!(split_statements("'\\", &plain)[0].end, 2);
    let body = "CREATE FUNCTION f() RETURNS int AS $body$\nBEGIN\n  x := 1;\n  y := 2;\nEND;\n$body$ LANGUAGE plpgsql; SELECT 2";
    let out = texts(body, &plain);
    assert_eq!(out.len(), 2);
    assert!(out[0].contains("y := 2;"));
    // A trailing `E` of a longer name is no escape prefix.
    let tail = "SELECT TABLEE'x\\'y'; SELECT 2";
    let escaping = with(|o| {
        o.backslash_escapes = false;
        o.postgres_escape_strings = true;
    });
    assert_eq!(texts(tail, &escaping), texts(tail, &ordinary));
}

#[test]
fn split_offsets_and_cursor() {
    let plain = LexOptions::default();
    let source = "  SELECT 1  ;  SELECT 2";
    let out = split_statements(source, &plain);
    assert_eq!((out[0].start, out[0].end), (0, 12));
    assert_eq!((out[1].start, out[1].end), (13, source.len()));

    let at = |source: &str, cursor| statement_at_cursor(source, cursor, &plain).map(|s| s.text);
    let three = "SELECT 1; SELECT 2; SELECT 3";
    assert_eq!(at(three, 0).as_deref(), Some("SELECT 1"));
    assert_eq!(at(three, 12).as_deref(), Some("SELECT 2"));
    assert_eq!(at(three, three.len() + 50).as_deref(), Some("SELECT 3"));

    let two = "SELECT 1;\n\nDELETE FROM t;\n";
    assert_eq!(at(two, 9).as_deref(), Some("SELECT 1"));
    assert_eq!(at(two, 10).as_deref(), Some("SELECT 1"));
    assert_eq!(at(two, 11).as_deref(), Some("DELETE FROM t"));
    assert_eq!(at(two, two.len()).as_deref(), Some("DELETE FROM t"));
}

#[test]
fn split_compound_blocks() {
    let compound = with(|o| o.compound_blocks = true);
    let trigger =
        "CREATE TRIGGER t AFTER INSERT ON n BEGIN UPDATE n SET b = 1; DELETE FROM x; END; SELECT 1";
    assert_eq!(
        texts(trigger, &compound),
        [
            "CREATE TRIGGER t AFTER INSERT ON n BEGIN UPDATE n SET b = 1; DELETE FROM x; END",
            "SELECT 1"
        ]
    );
    let nested = "CREATE PROCEDURE p() BEGIN IF 1 THEN SELECT CASE WHEN 1 THEN 2 END; END IF; BEGIN SELECT 3; END; END; CALL p()";
    let out = texts(nested, &compound);
    assert_eq!(out.len(), 2);
    assert_eq!(out[1], "CALL p()");
    assert_eq!(texts("BEGIN; SELECT 1; COMMIT", &compound).len(), 3);
    let plain = LexOptions::default();
    assert_eq!(
        texts("CREATE TRIGGER t BEGIN SELECT 1; END", &plain).len(),
        2
    );
}

#[test]
fn split_delimiter_directive() {
    let mysql = SqlDialect::Mysql.lex_options();
    let source = "DELIMITER $$\nCREATE TRIGGER t BEFORE INSERT ON a FOR EACH ROW\nBEGIN\n  SET @a = 1;\n  SET @b = 2;\nEND$$\n";
    let out = split_statements(source, &mysql);
    assert_eq!(out.len(), 1);
    assert!(out[0].text.ends_with("END") && out[0].text.contains("SET @b = 2;"));
    assert_eq!(out[0].delimiter.as_deref(), Some("$$"));

    let changes = "SELECT 1;\nDELIMITER $$\nSELECT 2; SELECT 3$$\nDELIMITER //\nSELECT 4$$ SELECT 5//\nDELIMITER ;\nCREATE PROCEDURE p() BEGIN SELECT 6; END;\nSELECT 7";
    let out = split_statements(changes, &mysql);
    assert_eq!(
        out.iter().map(|s| s.text.as_str()).collect::<Vec<_>>(),
        [
            "SELECT 1",
            "SELECT 2; SELECT 3",
            "SELECT 4$$ SELECT 5",
            "CREATE PROCEDURE p() BEGIN SELECT 6; END",
            "SELECT 7"
        ]
    );
    assert_eq!(
        out.iter()
            .map(|s| s.delimiter.as_deref())
            .collect::<Vec<_>>(),
        [None, Some("$$"), Some("//"), None, None]
    );

    let body = "SELECT '$$', \"$$\", `a$$b`\n-- $$ line\n# $$ hash\n/* $$ block */ 1";
    assert_eq!(
        texts(&format!("DELIMITER $$\n{body}$$\nSELECT 2$$"), &mysql),
        [body, "SELECT 2"]
    );
    for source in [
        "-- DELIMITER $$\nSELECT 1; SELECT 2",
        "SELECT 'x\nDELIMITER $$\ny'; SELECT 2",
        "/* c\nDELIMITER $$\n*/ SELECT 1; SELECT 2",
        "SELECT 1; DELIMITER $$\nSELECT 2$$",
    ] {
        assert!(
            split_script(source, &mysql).directives.is_empty(),
            "{source:?}"
        );
    }
    let crlf = split_script(
        "select 1;\r\n  dElImItEr\t$$\r\nSELECT 2$$\r\nDELIMITER ;\r\nSELECT 3",
        &mysql,
    );
    assert_eq!(
        crlf.directives
            .iter()
            .map(|d| d.delimiter.as_str())
            .collect::<Vec<_>>(),
        ["$$", ";"]
    );
    assert_eq!(crlf.statements.len(), 3);
    for source in [
        "DELIMITER",
        "DELIMITER \nSELECT 1",
        "DELIMITER \\\\\nSELECT 1",
        "DELIMITER 'ab\nSELECT 1",
    ] {
        let out = split_script(source, &mysql);
        assert!(out.directives.is_empty(), "{source:?}");
        assert_eq!(out.statements.len(), 1, "{source:?}");
    }
    let quoted = split_script("DELIMITER '$$'\nSELECT 1$$", &mysql);
    assert_eq!(quoted.directives[0].delimiter, "$$");
    let noted = split_script("DELIMITER $$ -- note\nSELECT 1$$", &mysql);
    assert_eq!(noted.statements[0].text, "SELECT 1");
    assert_eq!(
        texts("DELIMITER $$;\nSELECT 1; SELECT 2$$;\nSELECT 3", &mysql),
        ["SELECT 1; SELECT 2", "SELECT 3"]
    );
    for (source, expected) in [
        (
            "SELECT 1\nDELIMITER $$\nSELECT 2$$",
            vec!["SELECT 1", "SELECT 2"],
        ),
        ("-- banner\nDELIMITER $$\nSELECT 2$$", vec!["SELECT 2"]),
        ("SELECT 1;\n-- Dump completed", vec!["SELECT 1"]),
        ("SELECT 1; /* c */ # h", vec!["SELECT 1"]),
        ("/*!50003 SET x = 1 */;", vec!["/*!50003 SET x = 1 */"]),
        ("/*M!100100 SET x = 1 */;", vec!["/*M!100100 SET x = 1 */"]),
        ("DELIMITER $$\nSELECT a$$b$$", vec!["SELECT a", "b"]),
    ] {
        assert_eq!(texts(source, &mysql), expected, "{source:?}");
    }
    let sqlite = SqlDialect::Sqlite.lex_options();
    let dumped = "DELIMITER $$\nSELECT 1; SELECT 2$$";
    assert_eq!(
        texts(dumped, &sqlite),
        ["DELIMITER $$\nSELECT 1", "SELECT 2$$"]
    );
    assert_eq!(texts(dumped, &SqlDialect::Postgres.lex_options()).len(), 1);

    // The scripts the flow tests run against a server.
    let contracts: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../kira-space/tests/contract/studio-console-script.json"
    ))
    .unwrap_or_default();
    for key in ["delimiter", "dump"] {
        let script = contracts[format!("mysql#{key}Script")].as_str();
        let expected: Vec<String> =
            serde_json::from_value(contracts[format!("mysql#{key}Statements")].clone())
                .unwrap_or_default();
        assert!(!expected.is_empty());
        assert_eq!(texts(script.unwrap_or_default(), &mysql), expected, "{key}");
    }
}

fn tokens(source: &str, edit: impl FnOnce(&mut TokenOptions<'static>)) -> Node {
    let mut options = TokenOptions::for_dialect(SqlDialect::Postgres);
    options.lex = with(|o| o.backslash_escapes = false);
    edit(&mut options);
    tokenize(source, &options)
}

fn kinds(node: &Node) -> Vec<NodeKind> {
    node.children.iter().map(|c| c.kind).collect()
}

#[test]
fn token_tree() {
    use NodeKind::{
        CompositeIdentifier, Dot, Identifier, Keyword, Null, Number, OpenParen, Operator, Parens,
        Punctuation, QuotedIdentifier, Semicolon, String,
    };
    let count = |source: &str| tokens(source, |_| {}).children.len();
    for (source, expected) in [
        ("SELECT 1; SELECT 2;", 2),
        ("SELECT 1; SELECT 2", 2),
        ("SELECT 'a;b'; SELECT 2;", 2),
        ("SELECT 1 -- comment; still one statement\n;", 1),
        ("SELECT 1 /* a; b */;", 1),
        ("SELECT $$a;b$$;", 1),
        ("SELECT f(1; 2);", 1),
        ("SELECT 1;;SELECT 2;", 2),
        ("SELECT 'abc", 1),
        ("SELECT 1 /* abc", 1),
        ("SELECT $$abc", 1),
    ] {
        assert_eq!(count(source), expected, "{source:?}");
    }
    let root = tokens("SELECT f(g(1, 2));", |_| {});
    let parens = &root.children[0].children[2];
    assert_eq!(parens.kind, Parens);
    assert_eq!(
        kinds(parens),
        [OpenParen, Identifier, Parens, NodeKind::CloseParen]
    );
    let open = "SELECT f(1, 2";
    let root = tokens(open, |_| {});
    assert_eq!(root.children[0].children[2].to, open.len());

    let root = tokens("SELECT a.b.c;", |_| {});
    let statement = &root.children[0];
    assert_eq!(kinds(statement), [Keyword, CompositeIdentifier, Semicolon]);
    assert_eq!(
        kinds(&statement.children[1]),
        [Identifier, Dot, Identifier, Dot, Identifier]
    );
    let root = tokens("SELECT f(a.b);", |_| {});
    assert_eq!(
        root.children[0].children[2].children[1].kind,
        CompositeIdentifier
    );

    let root = tokens("SELECT \"x\";", |_| {});
    assert_eq!(root.children[0].children[1].kind, QuotedIdentifier);
    let root = tokens("SELECT \"x\", `y`;", |o| o.identifier_quotes = "`");
    assert_eq!(
        kinds(&root.children[0]),
        [Keyword, String, Punctuation, QuotedIdentifier, Semicolon]
    );
    let escaped = "SELECT 'a\\'b';";
    let root = tokens(escaped, |o| o.lex.backslash_escapes = true);
    assert_eq!(root.children[0].children[1].to, "SELECT 'a\\'b'".len());
    let root = tokens("SELECT 'a\\'||'b';", |_| {});
    assert_eq!(
        kinds(&root.children[0]),
        [Keyword, String, Operator, String, Semicolon]
    );
    let root = tokens("SELECT id, NULL, Null, foo FROM t;", |_| {});
    assert_eq!(
        kinds(&root.children[0]),
        [
            Keyword,
            Identifier,
            Punctuation,
            Null,
            Punctuation,
            Null,
            Punctuation,
            Identifier,
            Keyword,
            Identifier,
            Semicolon
        ]
    );
    let numbers = "SELECT 1, 1.5, 1e6, 1E-6, 0x1F;";
    let root = tokens(numbers, |_| {});
    let found: Vec<&str> = root.children[0]
        .children
        .iter()
        .filter(|n| n.kind == Number)
        .map(|n| n.text(numbers))
        .collect();
    assert_eq!(found, ["1", "1.5", "1e6", "1E-6", "0x1F"]);
}

#[test]
fn lint_vectors() {
    let kinds = |source: &str, options: LexOptions| {
        lint_sql(source, &options)
            .into_iter()
            .map(|i| i.kind)
            .collect::<Vec<_>>()
    };
    let plain = LexOptions::default();
    assert_eq!(kinds("SELECT '\\'", plain), [LintKind::UnterminatedString]);
    assert_eq!(
        kinds(
            "SELECT 'foo\\'; SELECT (1",
            with(|o| o.backslash_escapes = false)
        ),
        [LintKind::UnbalancedParenthesis]
    );
    assert!(kinds("SELECT a$b$c FROM t", with(|o| o.dollar_quoting = false)).is_empty());
    assert_eq!(
        kinds("SELECT $$ never closes", plain),
        [LintKind::UnterminatedDollarQuote]
    );
}

#[test]
fn vocabulary_and_quoting() {
    for dialect in [
        SqlDialect::Postgres,
        SqlDialect::Mysql,
        SqlDialect::Sqlite,
        SqlDialect::Clickhouse,
    ] {
        assert!(
            super::keywords::REQUIRED_MINIMUM
                .iter()
                .all(|w| keywords_for(dialect).contains(w))
        );
    }
    let clickhouse = types_for(SqlDialect::Clickhouse);
    assert!(clickhouse.contains("lowcardinality") && !clickhouse.contains("varchar"));
    assert!(types_for(SqlDialect::Mysql).contains("varchar"));
    assert_eq!(
        quote_ident(Some(SqlDialect::Clickhouse), "a\\`"),
        "`a\\\\```"
    );
    assert_eq!(quote_ident(None, "a\"b"), "\"a\"\"b\"");
    assert_eq!(quote_literal(Some(SqlDialect::Postgres), "a\\'"), "'a\\'''");
    assert!(ident_needs_quoting("User") && ident_needs_quoting("select"));
    assert!(!ident_needs_quoting("user_id2"));
}

#[test]
fn only_a_lone_query_is_explainable() {
    for (sql, expected) in [
        ("SELECT 1", true),
        ("SELECT 1;", true),
        ("SELECT 1;  \n", true),
        ("/* a */ with x as (select 1) select * from x", true),
        ("SELECT 1; DELETE FROM t", false),
        ("SELECT 1; DELETE FROM t;", false),
        ("-- note\nSELECT 1; DELETE FROM t", false),
        ("DELETE FROM t", false),
    ] {
        assert_eq!(is_explainable(sql), expected, "{sql}");
    }
}

fn contract(name: &str) -> Vec<String> {
    let all: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../kira-space/tests/contract/studio-console-script.json"
    ))
    .expect("the contract reads");
    serde_json::from_value(all[name].clone()).expect("a statement list")
}

fn list(statements: &[&str]) -> Vec<String> {
    statements.iter().map(|s| (*s).to_owned()).collect()
}

fn target(connection_id: &str) -> Target {
    Target {
        connection_id: connection_id.to_owned(),
        path: "database:app".to_owned(),
    }
}

/// Runs `statements` on a fresh tracker and answers whether closing the tab would ask.
fn open_after(kind: &str, statements: Vec<String>, outcome: RunOutcome) -> bool {
    let mut transactions = Transactions::default();
    transactions.track("a1", kind, target("a"), &statements, outcome);
    transactions.has_open("a1")
}

fn failed(index: usize, errno: u64) -> RunOutcome {
    RunOutcome {
        failed: Some(Failure {
            index: Some(index),
            errno: Some(errno),
        }),
        open: None,
    }
}

fn reported(open: bool) -> RunOutcome {
    RunOutcome {
        failed: None,
        open: Some(open),
    }
}

#[test]
fn what_a_run_leaves_open() {
    let ran = RunOutcome::default();
    let ddl = contract("mysql#implicitCommit")[..3].to_vec();
    let check = contract("mysql#checkTable")[..3].to_vec();
    let no_index = RunOutcome {
        failed: Some(Failure::default()),
        open: None,
    };
    for (kind, statements, outcome, open) in [
        ("mysql", ddl.clone(), ran, false),
        ("postgres", ddl, ran, true),
        ("mysql", contract("mysql#chain"), ran, true),
        ("mysql", contract("mysql#failing"), failed(2, 1366), true),
        ("mysql", contract("mysql#failing"), ran, false),
        (
            "mysql",
            contract("mysql#parseErrorDDL"),
            failed(2, 1064),
            true,
        ),
        (
            "mysql",
            contract("mysql#runtimeErrorDDL"),
            failed(2, 1050),
            false,
        ),
        ("mysql", list(&["BEGIN", "COMMIT"]), failed(1, 1213), true),
        ("mysql", list(&["BEGIN"]), no_index, false),
        ("mysql", check, ran, false),
        ("mysql", contract("mysql#reset"), failed(2, 1227), false),
        ("mysql", contract("mysql#call"), ran, true),
        ("mysql", list(&["# note\nBEGIN"]), ran, true),
        (
            "mysql",
            list(&["BEGIN", "# drop it\nDROP TABLE t"]),
            ran,
            false,
        ),
        ("postgres", list(&["/* a /* b */ c */ BEGIN"]), ran, true),
        ("postgres", list(&["SELECT 1"]), reported(true), true),
        (
            "mariadb",
            list(&["BEGIN", "CHECK TABLE t"]),
            reported(false),
            false,
        ),
        ("sqlite", list(&["SAVEPOINT s1"]), ran, true),
    ] {
        assert_eq!(
            open_after(kind, statements.clone(), outcome),
            open,
            "{kind} {statements:?} {outcome:?}"
        );
    }
    assert_eq!(
        strip_leading_comments("# note\nBEGIN", "postgres"),
        "# note\nBEGIN"
    );
    assert_eq!(
        strip_leading_comments("/* a /* b */ c */ BEGIN", "mysql"),
        "c */ BEGIN"
    );
    assert_eq!(
        strip_leading_comments("/* never closed BEGIN", "postgres"),
        ""
    );
    let details =
        serde_json::json!({ "statementIndex": 2, "sqlErrno": 1064, "inTransaction": true });
    assert_eq!(
        RunOutcome::failure(Some(&details)),
        RunOutcome {
            open: Some(true),
            ..failed(2, 1064)
        }
    );
    assert_eq!(RunOutcome::failure(None).open, None);
}

#[test]
fn what_ends_a_session() {
    let end = |statements: Vec<String>| {
        let mut transactions = Transactions::default();
        transactions.track(
            "a1",
            "mysql",
            target("a"),
            &statements,
            RunOutcome::default(),
        );
        transactions.take("a1").map(|end| end.statements)
    };
    assert_eq!(
        end(list(&["BEGIN", "USE other_db"])),
        Some(list(&["ROLLBACK"]))
    );
    assert_eq!(
        end(contract("mysql#autocommitOff")),
        Some(contract("mysql#autocommitClose"))
    );
    assert_eq!(
        end(list(&["SET autocommit=0", "COMMIT"])),
        Some(list(&["SET autocommit=1"]))
    );
    assert_eq!(
        end(list(&["SET autocommit=0", "BEGIN", "SET autocommit=1"])),
        None
    );
    let mut xa = contract("mysql#xa");
    assert_eq!(
        end(xa.clone()),
        Some(list(&["XA END 'kira_xa'", "XA ROLLBACK 'kira_xa'"]))
    );
    xa.push("XA END 'kira_xa'".to_owned());
    assert_eq!(end(xa), Some(list(&["XA ROLLBACK 'kira_xa'"])));
    assert_eq!(
        end(list(&[
            "XA START 'x'",
            "XA END 'x'",
            "XA PREPARE 'x'",
            "XA COMMIT 'x'"
        ])),
        None
    );
}

#[test]
fn a_transaction_belongs_to_the_connection() {
    let ran = RunOutcome::default();
    let mut t = Transactions::default();
    t.track("a1", "postgres", target("a"), &list(&["BEGIN"]), ran);
    t.track("a2", "postgres", target("a"), &list(&["SELECT 1"]), ran);
    t.track("b1", "postgres", target("b"), &list(&["SELECT 1"]), ran);
    assert!(!t.has_open("a1") && !t.has_open("b1"));
    assert_eq!(t.take("a1"), None);
    assert!(t.has_open("a2"));
    t.forget_connection("a");
    assert!(!t.has_open("a2"));
}

#[test]
fn format_keeps_a_closing_block_comment_on_its_line() {
    for (source, line) in [
        ("select * from notes /* big */", "  notes /* big */"),
        ("select *\n/* own line */\nfrom notes", "/* own line */"),
        ("select a -- x\n/* b */\nfrom t", "/* b */"),
    ] {
        let formatted = format_sql(source, SqlDialect::Sqlite).text;
        assert!(
            formatted
                .lines()
                .any(|l| l.trim_start() == line.trim_start()),
            "{formatted}"
        );
    }
}

#[test]
fn format_never_changes_a_literal() {
    for (dialect, source, literals) in [
        (
            SqlDialect::Postgres,
            r"select * from t where path = 'C:\' and name = 'a  or  b'",
            &[r"'C:\'", "'a  or  b'"][..],
        ),
        (
            SqlDialect::Sqlite,
            r#"select 'C:\', "a  and  b", [c  from  d] from t"#,
            &[r"'C:\'", r#""a  and  b""#, "[c  from  d]"],
        ),
        (
            SqlDialect::Mysql,
            r"select 'a\\', 'from  x' from t",
            &[r"'a\\'", "'from  x'"],
        ),
        (
            SqlDialect::Postgres,
            "select $$a   b$$, $f$ begin  select 1; end $f$",
            &["$$a   b$$", "$f$ begin  select 1; end $f$"],
        ),
    ] {
        let formatted = format_sql(source, dialect);
        assert!(formatted.failures.is_empty(), "{source}");
        assert_ne!(formatted.text, source);
        for literal in literals {
            assert!(formatted.text.contains(literal), "{}", formatted.text);
        }
    }
}
