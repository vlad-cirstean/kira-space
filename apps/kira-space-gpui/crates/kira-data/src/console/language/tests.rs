use super::*;

fn english() -> Rc<Translator> {
    Rc::new(Translator::new("en".parse().unwrap()))
}

fn mongo() -> ConsoleLanguage {
    ConsoleLanguage::Mongo(MongoNames {
        collections: vec!["users".to_owned()],
        fields: HashMap::from([("users".to_owned(), vec!["email".to_owned()])]),
    })
}

fn formatted(input: &str) -> Formatted {
    Formatter::of(&mongo()).unwrap().run(input)
}

#[test]
fn mongo_arguments_reindent_and_keep_constructors() {
    let cases = [
        ("db.c.find({a:1,})", "db.c.find({\n  \"a\": 1\n})"),
        ("db.c.countDocuments()", "db.c.countDocuments()"),
        (
            "db.c.find({_id: ObjectId(\"5\")})",
            "db.c.find({\n  \"_id\": ObjectId(\"5\")\n})",
        ),
        (
            "db.c.updateOne({a:1},{$set:{}})",
            "db.c.updateOne(\n  {\n    \"a\": 1\n  },\n  {\n    \"$set\": {}\n  }\n)",
        ),
        (
            "db.a.find({x:1});db.b.find([]);",
            "db.a.find({\n  \"x\": 1\n});\n\ndb.b.find([]);",
        ),
    ];
    for (input, want) in cases {
        assert_eq!(formatted(input).text, want, "{input}");
    }
}

#[test]
fn a_refused_statement_stays_as_typed() {
    let out = formatted("db.a.find({x:1});db.c.frobnicate({y:2})");
    assert!(out.ok);
    assert_eq!(out.failures.len(), 1);
    assert_eq!(
        out.text,
        "db.a.find({\n  \"x\": 1\n});\n\ndb.c.frobnicate({y:2})"
    );
    for refused in ["db.c.find({}).limit(5)", "db.c.find({a:1)", "nope"] {
        let out = formatted(refused);
        assert!(!out.ok, "{refused}");
        assert_eq!(out.text, refused);
    }
}

fn marked(language: ConsoleLanguage, input: &str) -> Vec<(String, String)> {
    language
        .service(english())
        .diagnose(input)
        .into_iter()
        .map(|d| (input[d.range].to_owned(), d.message))
        .collect()
}

fn ranges(language: ConsoleLanguage, input: &str) -> Vec<String> {
    marked(language, input).into_iter().map(|m| m.0).collect()
}

#[test]
fn mongo_lint_marks_the_fault() {
    assert!(ranges(mongo(), "  ").is_empty());
    // A comment inside an argument is refused, as the web does; around the call it is skipped.
    assert!(ranges(mongo(), "/* ) */ db.c.find({ a: \"(\" })").is_empty());
    assert_eq!(ranges(mongo(), "db.c.find({a:1)"), [")", "(", "{"]);
    assert_eq!(ranges(mongo(), "db.c.find(\"x)"), ["\"x)"]);
    assert_eq!(ranges(mongo(), "db.c.frob()"), ["frob"]);
    assert_eq!(ranges(mongo(), "db.c.find({a: b})"), ["{a: b}"]);
}

#[test]
fn redis_lint_and_commands() {
    assert_eq!(ranges(ConsoleLanguage::Redis, "GET 'a"), ["'a"]);
    assert_eq!(
        ranges(ConsoleLanguage::Redis, "GET a\nGET b"),
        ["GET a\nGET b"]
    );
    let redis = ConsoleLanguage::Redis.service(english());
    assert!(redis.complete("GET a; SE", 9, false).is_some());
    assert!(redis.complete("GET SE", 6, false).is_none());
}

#[test]
fn mongo_completion_follows_the_position() {
    let service = mongo().service(english());
    let labels = |input: &str| -> Vec<String> {
        service
            .complete(input, input.len(), false)
            .map(|c| c.options.into_iter().map(|o| o.label).collect())
            .unwrap_or_default()
    };
    assert_eq!(labels("db."), ["users"]);
    assert_eq!(labels("db.users.")[0], "find");
    assert_eq!(labels("db.users.find({ $")[0], "$eq");
    assert_eq!(labels("db.users.find({ e")[0], "email");
    assert!(labels("db.users.find({ ").is_empty());
}
