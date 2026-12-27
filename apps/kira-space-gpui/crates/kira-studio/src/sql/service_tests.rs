use super::*;

const DIALECT: SqlDialect = SqlDialect::Postgres;
const DDL: &str = "CREATE TABLE public.users (id int PRIMARY KEY, name text NOT NULL);\n\
    CREATE INDEX i ON users (name);\n\
    COMMENT ON COLUMN public.users.name IS 'who';\n\
    CREATE TABLE orders (id int, user_id int REFERENCES users(id), PRIMARY KEY (id));\n\
    ALTER TABLE orders ADD COLUMN note varchar(10) DEFAULT 'x';";

fn schema() -> DdlSchema {
    parse_ddl(DIALECT, DDL)
}

fn labels(source: &str) -> Vec<String> {
    sql_completion(
        DIALECT,
        &schema(),
        &["audit".to_owned()],
        source,
        source.len(),
        false,
    )
    .map(|c| c.options.into_iter().map(|o| o.label).collect())
    .unwrap_or_default()
}

#[test]
fn ddl_reads_types_flags_and_later_statements() {
    let schema = schema();
    let users = schema.find(Some("public"), "USERS").unwrap();
    let name = users.column("name").unwrap();
    assert!(name.not_null && name.indexed);
    assert_eq!(name.description.as_deref(), Some("who"));
    let orders = schema.find(None, "orders").unwrap();
    let types: Vec<&str> = orders
        .columns
        .iter()
        .map(|c| c.data_type.as_str())
        .collect();
    assert_eq!(types, ["int", "int", "varchar(10)"]);
}

#[test]
fn completion_follows_the_position() {
    let source = "select * from users u where u.";
    let at = source.len();
    let columns = sql_completion(DIALECT, &schema(), &[], source, at, false).unwrap();
    assert_eq!(columns.from, at);
    assert_eq!(columns.options[0].label, "id");
    assert_eq!(columns.options[0].boost, 1);
    assert_eq!(labels("select * from public."), ["users"]);
    assert_eq!(
        labels("select * from "),
        ["public", "users", "orders", "audit"]
    );
    assert!(labels("sel").iter().any(|l| l == "SELECT"));
    assert!(labels("select ").is_empty());
}

fn problems(source: &str) -> Vec<String> {
    ddl_problems(DIALECT, source, &schema())
        .iter()
        .map(|p| source[p.range.clone()].to_owned())
        .collect()
}

#[test]
fn only_what_the_ddl_disproves_is_marked() {
    assert_eq!(problems("select * from nope"), ["nope"]);
    assert_eq!(problems("select u.nope, u.id from users u"), ["nope"]);
    // A common table expression shadows the table of its name.
    assert!(problems("with users as (select 1) select users.nope from users").is_empty());
    assert!(problems("select * from users u join orders o on o.user_id = u.id").is_empty());
}

#[test]
fn hover_resolves_aliases_and_bare_columns() {
    let hover = |source: &str, word: &str| {
        sql_hover(DIALECT, &schema(), source, source.find(word).unwrap() + 1)
    };
    let Some(SqlHover::Column { lines, .. }) = hover("select u.name from users u", "name") else {
        panic!("column")
    };
    assert_eq!(lines, ["users.name — text", "NOT NULL, INDEXED", "who"]);
    assert!(matches!(
        hover("select * from users", "users"),
        Some(SqlHover::Table { .. })
    ));
    assert!(hover("select note from orders", "note").is_some());
    assert!(hover("select id from users, orders", "id").is_none());
}

#[test]
fn format_keeps_terminators_and_refuses_broken_statements() {
    let format = |source: &str, dialect| format_sql(source, dialect);
    assert!(format("select 1;", DIALECT).text.ends_with(';'));
    assert!(!format("select 1", DIALECT).text.ends_with(';'));
    let out = format("SELECT 1 -- first\n;\nSELECT 2;", SqlDialect::Sqlite);
    assert!(out.text.contains("-- first\n;"), "{}", out.text);
    let broken = format("select (1; select 2", DIALECT);
    assert_eq!(broken.failures.len(), 1);
    assert_eq!(broken.failures[0].0, 0);
    assert!(broken.ok);
    let all = format("select 'x", DIALECT);
    assert!(!all.ok);
    assert_eq!(all.text, "select 'x");
}

#[test]
fn a_delimiter_script_keeps_its_directives() {
    let script = "select 1;\nDELIMITER $$\nCREATE TRIGGER t BEFORE INSERT ON a FOR EACH ROW \
        BEGIN SET NEW.b = 1; END$$\nselect 2 -- note\n$$\nDELIMITER ;\nselect 3";
    let lex = SqlDialect::Mysql.lex_options();
    let shape = |text: &str| -> Vec<Option<String>> {
        split_script(text, &lex)
            .statements
            .into_iter()
            .map(|s| s.delimiter)
            .collect()
    };
    let once = format_sql(script, SqlDialect::Mysql).text;
    assert!(
        once.contains("DELIMITER $$") && once.contains("-- note\n$$"),
        "{once}"
    );
    assert!(once.trim_end().ends_with('3'));
    assert_eq!(shape(&once), shape(script));
    assert_eq!(
        shape(&format_sql(&once, SqlDialect::Mysql).text),
        shape(&once)
    );
}
