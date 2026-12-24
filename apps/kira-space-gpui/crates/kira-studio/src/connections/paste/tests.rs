use std::collections::BTreeMap;

use super::Field::{AuthSource, Database, Host, Password, Port, Profile, Region, Username};
use super::*;

type Row = (
    &'static str,
    &'static str,
    &'static [(Field, &'static [&'static str])],
);

/// The web parser's vectors: kind, pasted text, expected candidates.
const ROWS: &[Row] = &[
    // two labels on a line
    (
        "postgres",
        "user: foo  pass: bar",
        &[(Username, &["foo"]), (Password, &["bar"])],
    ),
    // single-space pair with explicit separators
    (
        "postgres",
        "user: foo pass: bar",
        &[(Username, &["foo"]), (Password, &["bar"])],
    ),
    // equals lines
    (
        "postgres",
        "username=foo\npassword=bar",
        &[(Username, &["foo"]), (Password, &["bar"])],
    ),
    // arrow separator
    (
        "postgres",
        "login -> foo\npwd => bar",
        &[(Username, &["foo"]), (Password, &["bar"])],
    ),
    // tab separator
    (
        "postgres",
        "user\tfoo\npassword\tbar",
        &[(Username, &["foo"]), (Password, &["bar"])],
    ),
    // whitespace separator at line start
    (
        "postgres",
        "user foo\npassword bar",
        &[(Username, &["foo"]), (Password, &["bar"])],
    ),
    // prose mid-line is not a label
    ("postgres", "my password is hunter2", &[]),
    // quoted value keeps ; : = and spaces
    (
        "postgres",
        "password: \"a;b:c=d e\"",
        &[(Password, &["a;b:c=d e"])],
    ),
    // escaped quote in double quotes
    ("postgres", "password=\"a\\\"b\"", &[(Password, &["a\"b"])]),
    // single quote keeps backslash
    ("postgres", "password='a\\b'", &[(Password, &["a\\b"])]),
    // unterminated quote takes the rest
    ("postgres", "password=\"abc", &[(Password, &["abc"])]),
    // password with ; : = space # and no later label
    (
        "postgres",
        "password: a;b:c=d e #x",
        &[(Password, &["a;b:c=d e #x"])],
    ),
    // inline pair split by ;
    (
        "postgres",
        "password=x; user=y",
        &[(Password, &["x"]), (Username, &["y"])],
    ),
    // .env block with export and comments
    (
        "postgres",
        "# creds\nexport PGUSER=alice\n// note\nexport PGPASSWORD=\"p w\"\n",
        &[(Username, &["alice"]), (Password, &["p w"])],
    ),
    // libpq env names
    (
        "postgres",
        "PGHOST=db.example.com\nPGPORT=5433\nPGUSER=u\nPGPASSWORD=p\nPGDATABASE=app",
        &[
            (Host, &["db.example.com"]),
            (Port, &["5433"]),
            (Username, &["u"]),
            (Password, &["p"]),
            (Database, &["app"]),
        ],
    ),
    // DB_ prefix
    (
        "postgres",
        "DB_USER=u\nDB_PASSWORD=p",
        &[(Username, &["u"]), (Password, &["p"])],
    ),
    // MYSQL_PWD
    ("mysql", "MYSQL_PWD=s3cret", &[(Password, &["s3cret"])]),
    // DSN key=value;
    (
        "postgres",
        "Server=h;Port=5433;User Id=u;Password=p;Database=d",
        &[
            (Host, &["h"]),
            (Port, &["5433"]),
            (Username, &["u"]),
            (Password, &["p"]),
            (Database, &["d"]),
        ],
    ),
    // DSN password holding ; with no later label
    (
        "postgres",
        "Password=a;b;Database=d",
        &[(Password, &["a;b"]), (Database, &["d"])],
    ),
    // Data Source / Initial Catalog
    (
        "postgres",
        "Data Source=h;Initial Catalog=d",
        &[(Host, &["h"]), (Database, &["d"])],
    ),
    // psql flags with positional db
    (
        "postgres",
        "psql -h db -p 5433 -U alice mydb",
        &[
            (Host, &["db"]),
            (Port, &["5433"]),
            (Username, &["alice"]),
            (Database, &["mydb"]),
        ],
    ),
    // env password before psql
    (
        "postgres",
        "PGPASSWORD='x y' psql -h db -U alice",
        &[
            (Password, &["x y"]),
            (Host, &["db"]),
            (Username, &["alice"]),
        ],
    ),
    // mysql attached -p and port
    (
        "mysql",
        "mysql -u u -pSecret -h h -P 3307 db",
        &[
            (Username, &["u"]),
            (Password, &["Secret"]),
            (Host, &["h"]),
            (Port, &["3307"]),
            (Database, &["db"]),
        ],
    ),
    // mysql detached -p prompts
    ("mysql", "mysql -u u -p", &[(Username, &["u"])]),
    // CLI line cut at a bare pipe
    (
        "postgres",
        "psql -h h -U u | tee log",
        &[(Host, &["h"]), (Username, &["u"])],
    ),
    // dollar variable kept literal
    (
        "postgres",
        "psql -h h -U u -d db -W $PGPASSWORD",
        &[
            (Host, &["h"]),
            (Username, &["u"]),
            (Database, &["db", "$PGPASSWORD"]),
        ],
    ),
    // unterminated quote reads to end of line
    (
        "mysql",
        "mysql -u u -p'pa ss",
        &[(Username, &["u"]), (Password, &["pa ss"])],
    ),
    // redis-cli
    (
        "redis",
        "redis-cli -h r -p 6380 -a \"pw 1\" -n 2",
        &[
            (Host, &["r"]),
            (Port, &["6380"]),
            (Password, &["pw 1"]),
            (Database, &["2"]),
        ],
    ),
    // mongosh auth db
    (
        "mongodb",
        "mongosh --host m --port 27018 -u u -p p --authenticationDatabase admin",
        &[
            (Host, &["m"]),
            (Port, &["27018"]),
            (Username, &["u"]),
            (Password, &["p"]),
            (AuthSource, &["admin"]),
        ],
    ),
    // kcat sasl properties
    (
        "kafka",
        "kcat -b broker:9093 -X sasl.username=u -X sasl.password=p",
        &[
            (Host, &["broker"]),
            (Port, &["9093"]),
            (Username, &["u"]),
            (Password, &["p"]),
        ],
    ),
    // JAAS line
    (
        "kafka",
        "sasl.jaas.config=org.apache.kafka.common.security.plain.PlainLoginModule required username=\"u\" password=\"p\";",
        &[(Username, &["u"]), (Password, &["p"])],
    ),
    // unknown client dash line, -p numeric is port
    (
        "postgres",
        "-h h -p5432",
        &[(Host, &["h"]), (Port, &["5432"])],
    ),
    // unknown client dash line, -p text is password
    (
        "postgres",
        "-u u -psecret",
        &[(Username, &["u"]), (Password, &["secret"])],
    ),
    // host:port split
    (
        "postgres",
        "host: h:5433",
        &[(Host, &["h"]), (Port, &["5433"])],
    ),
    // bracketed IPv6 with port
    (
        "postgres",
        "host=[::1]:5433",
        &[(Host, &["::1"]), (Port, &["5433"])],
    ),
    // port out of range dropped
    ("postgres", "host=h\nport=70000", &[(Host, &["h"])]),
    // redis non-numeric database dropped
    ("redis", "db=cache", &[]),
    // kafka brokers: first only
    (
        "kafka",
        "brokers=a:9092,b:9092",
        &[(Host, &["a"]), (Port, &["9092"])],
    ),
    // kafka has no database
    ("kafka", "user=u\ndatabase=d", &[(Username, &["u"])]),
    // postgres service maps to database
    ("postgres", "service=svc", &[(Database, &["svc"])]),
    // schema is not a database
    ("postgres", "schema=public", &[]),
    // authSource only for mongodb
    (
        "postgres",
        "authSource=admin\nuser=u",
        &[(Username, &["u"])],
    ),
    // URI in host is rejected
    ("postgres", "host=postgres://u:p@h/db", &[]),
    // AWS env: region and profile kept, keys never valued
    (
        "s3",
        "AWS_REGION=eu-west-1\nAWS_PROFILE=dev\nAWS_ACCESS_KEY_ID=AKIAXXXX\nAWS_SECRET_ACCESS_KEY=zzz\nAWS_SESSION_TOKEN=ttt",
        &[(Region, &["eu-west-1"]), (Profile, &["dev"])],
    ),
    // sqlite takes nothing
    ("sqlite", "user=u\npassword=p", &[]),
    // unlabelled two lines
    (
        "postgres",
        "alice\nhunter2",
        &[(Username, &["alice"]), (Password, &["hunter2"])],
    ),
    // unlabelled two tokens
    (
        "postgres",
        "alice hunter2",
        &[(Username, &["alice"]), (Password, &["hunter2"])],
    ),
    // unlabelled single token
    ("postgres", "hunter2", &[(Password, &["hunter2"])]),
    // prose yields nothing
    (
        "postgres",
        "please send me the database credentials today",
        &[],
    ),
    // unlabelled fallback skipped when a host was found
    ("postgres", "host: h", &[(Host, &["h"])]),
    // duplicates collapse
    ("postgres", "user=u\nUSERNAME=u", &[(Username, &["u"])]),
    // conflicting candidates keep document order
    ("postgres", "user=a\nlogin=b", &[(Username, &["a", "b"])]),
    // CRLF and BOM
    (
        "postgres",
        "\u{feff}user=a\r\npass=b\r\n",
        &[(Username, &["a"]), (Password, &["b"])],
    ),
];

fn plain(value: Value) -> String {
    match value {
        Value::Plain(text) => text,
        Value::Hidden(mut secret) => secret.take(),
    }
}

fn values(input: &str, kind: &str) -> BTreeMap<&'static str, Vec<String>> {
    parse(input, kind)
        .fields
        .into_iter()
        .map(|(field, list)| {
            (
                name(field),
                list.into_iter().map(|c| plain(c.value)).collect(),
            )
        })
        .collect()
}

fn name(field: Field) -> &'static str {
    match field {
        Host => "host",
        Port => "port",
        Database => "database",
        Username => "username",
        Password => "password",
        Region => "region",
        Profile => "profile",
        AuthSource => "authSource",
    }
}

#[test]
fn reads_the_web_vectors() {
    for (kind, input, expected) in ROWS {
        let expected: BTreeMap<_, Vec<String>> = expected
            .iter()
            .map(|(field, list)| (name(*field), list.iter().map(|v| (*v).to_owned()).collect()))
            .collect();
        assert_eq!(values(input, kind), expected, "{kind}: {input:?}");
    }
}

#[test]
fn the_cap_parses_nothing() {
    let found = parse(
        &format!("password={}", "a".repeat(MAX_PASTE_BYTES)),
        "postgres",
    );
    assert!(found.too_long && found.fields.is_empty());
}

#[test]
fn notes_and_debug_output_carry_no_secret() {
    let found = parse("AWS_SECRET_ACCESS_KEY=topsecret\nwhatever line", "s3");
    assert!(!format!("{found:?}").contains("topsecret"));
    assert_eq!(found.unrecognised, 1);
    let found = parse("PGPASSWORD=topsecret", "postgres");
    assert!(!format!("{found:?}").contains("topsecret"));
}

#[test]
fn shell_expansion_is_never_applied() {
    assert_eq!(
        values("mysql -u u -p\"$HOME\"x", "mysql")["password"],
        ["$HOMEx"]
    );
}

#[test]
fn labels_and_guessed_flags() {
    let found = parse("service=svc\nPGPASSWORD=p", "postgres");
    let database = &found.candidates(Database)[0];
    assert!(database.guessed);
    assert!(matches!(database.label(), Label::Written("service")));
    let password = &found.candidates(Password)[0];
    assert!(!password.guessed);
    assert!(matches!(password.label(), Label::Written("PGPASSWORD")));
}
