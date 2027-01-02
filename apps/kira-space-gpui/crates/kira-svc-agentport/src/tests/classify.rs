use crate::classify::{Part, Place, classify};

/// Location, name, value shape, flag adjacency and scheme split interact: a wrong answer leaks a
/// credential or seals a plain value.
#[test]
fn a_value_splits_by_place_name_and_shape() {
    use Place::{Arg, Command, Env, Header, Url};
    const LONG: &str = "Abcdefghijklmnopqrstuvwxyz0123456789";
    const KEBAB: &str = "some-long-kebab-case-name-with-many-words";
    let lit = Part::literal;
    let sec = Part::secret;
    let one = |text| vec![Part::literal(text)];
    let all = |text| vec![Part::secret(text)];
    let cases: Vec<(&str, Place, &str, Vec<Part>)> = vec![
        ("env secret name", Env("JIRA_TOKEN"), "abc", all("abc")),
        (
            "env plain name and value",
            Env("NODE_ENV"),
            "production",
            one("production"),
        ),
        ("env key suffix", Env("SSH_KEY"), "x", all("x")),
        (
            "env value prefix",
            Env("MARK"),
            "ghp_abcdef",
            all("ghp_abcdef"),
        ),
        (
            "env jwt value",
            Env("MARK"),
            "eyJhbGciOi.eyJzdWIi.sig",
            all("eyJhbGciOi.eyJzdWIi.sig"),
        ),
        ("env long mixed base64url", Env("MARK"), LONG, all(LONG)),
        ("env long lowercase word", Env("MARK"), KEBAB, one(KEBAB)),
        (
            "env reference stays",
            Env("API_KEY"),
            "${API_KEY}",
            one("${API_KEY}"),
        ),
        ("env empty stays", Env("API_KEY"), "", one("")),
        (
            "header bearer split",
            Header("Authorization"),
            "Bearer ghp_x",
            vec![lit("Bearer "), sec("ghp_x")],
        ),
        ("header custom sealed", Header("X-Api"), "v", all("v")),
        (
            "header safe",
            Header("Content-Type"),
            "application/json",
            one("application/json"),
        ),
        (
            "header safe case-insensitive",
            Header("accept"),
            "x",
            one("x"),
        ),
        (
            "header reference stays",
            Header("Authorization"),
            "Bearer ${gh}",
            one("Bearer ${gh}"),
        ),
        (
            "url userinfo",
            Url,
            "https://u:p@host/x",
            vec![lit("https://"), sec("u:p"), lit("@host/x")],
        ),
        (
            "url secret query",
            Url,
            "https://h/x?token=abc&a=b",
            vec![lit("https://h/x?token="), sec("abc"), lit("&a=b")],
        ),
        ("url plain", Url, "https://h/x?a=b", one("https://h/x?a=b")),
        (
            "url key query",
            Url,
            "https://maps.example/mcp?key=AIzaSyX",
            vec![lit("https://maps.example/mcp?key="), sec("AIzaSyX")],
        ),
        (
            "url credential-looking query value",
            Url,
            "https://h/x?q=ghp_abc&a=b",
            vec![lit("https://h/x?q="), sec("ghp_abc"), lit("&a=b")],
        ),
        (
            "url token in path",
            Url,
            "https://h/mcp/Abcdefghijklmnopqrstuvwxyz0123456789/x",
            vec![lit("https://h/mcp/"), sec(LONG), lit("/x")],
        ),
        (
            "env url userinfo",
            Env("DATABASE_URL"),
            "postgres://app:hunter2@db/x",
            vec![lit("postgres://"), sec("app:hunter2"), lit("@db/x")],
        ),
        (
            "env url plain",
            Env("DATABASE_URL"),
            "postgres://db/x",
            one("postgres://db/x"),
        ),
        (
            "arg url userinfo",
            Arg(""),
            "https://u:p@host/x",
            vec![lit("https://"), sec("u:p"), lit("@host/x")],
        ),
        ("command plain", Command, "npx", one("npx")),
        ("arg after secret flag", Arg("--api-key"), "xyz", all("xyz")),
        ("arg after plain flag", Arg("--port"), "8080", one("8080")),
        (
            "arg flag=value",
            Arg(""),
            "--token=abc",
            vec![lit("--token="), sec("abc")],
        ),
        ("arg flag only", Arg(""), "--token", one("--token")),
        ("arg prefix pattern", Arg(""), "sk-abcdef", all("sk-abcdef")),
    ];
    for (name, place, value, want) in cases {
        assert!(classify(place, value) == want, "{name}");
    }
}
