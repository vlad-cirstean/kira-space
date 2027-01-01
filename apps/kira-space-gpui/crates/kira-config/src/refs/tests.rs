use super::whole_secret;
use crate::{Ref, RefKind, ResolveError, Resolver, SecretError, refs};

#[test]
fn finds_references() {
    let found = refs("a ${HOME}/x ${secret:api.token} $${LITERAL} $ ${_X1}").unwrap();
    let want = [
        (RefKind::Env, "HOME", 2, 9),
        (RefKind::Secret, "api.token", 12, 31),
        (RefKind::Env, "_X1", 46, 52),
    ]
    .map(|(kind, name, start, end)| Ref {
        kind,
        name: name.to_owned(),
        start,
        end,
    });
    assert_eq!(found, want);
    for bad in [
        "${",
        "${A",
        "${A${B}}",
        "${}",
        "${1A}",
        "${secret:}",
        "${secret:Up}",
        "${other:x}",
        "${a b}",
    ] {
        assert!(refs(bad).is_err(), "{bad} accepted");
    }
}

#[test]
fn whole_secret_and_resolve() {
    assert!(whole_secret("${secret:a}"));
    assert!(!whole_secret("x${secret:a}"));
    assert!(!whole_secret("${secret:a}${secret:b}"));
    assert!(!whole_secret("${A}"));

    let env = |name: &str| (name == "HOST").then(|| "h".to_owned());
    let secrets = |namespace: &str, name: &str| {
        if namespace == "mod" && name == "tok" {
            Ok("S3CRET".to_owned())
        } else {
            Err(SecretError::Missing)
        }
    };
    let resolver = Resolver {
        env: &env,
        secrets: Some(&secrets),
        namespace: "mod",
    };
    let (out, used) = resolver
        .resolve("https://${HOST}/$${HOST}?t=${secret:tok}")
        .unwrap();
    assert_eq!(out, "https://h/${HOST}?t=S3CRET");
    assert_eq!(used.len(), 1);
    assert_eq!(used[0].placeholder, "${secret:tok}");
    assert!(!format!("{used:?}").contains("S3CRET"));

    let missing = resolver.resolve("${NOPE}").unwrap_err();
    assert!(missing.to_string().contains("NOPE"), "{missing}");
    let gone = resolver.resolve("${secret:gone}").unwrap_err();
    assert!(gone.to_string().contains("gone"), "{gone}");
    assert!(matches!(
        gone,
        ResolveError::Secret {
            error: SecretError::Missing,
            ..
        }
    ));
}
