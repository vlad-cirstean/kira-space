//! Substitutes the references of a string.

use std::fmt;

use crate::Problem;
use crate::refs::{RefKind, refs};

/// Why a secret could not be read. It holds no value.
#[derive(Debug)]
pub enum SecretError {
    /// The secret is not set.
    Missing,
    Failed(String),
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => f.write_str("configfs: secret not set"),
            Self::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for SecretError {}

/// The plaintext of one app secret in a namespace, the owning module's.
pub trait SecretSource: Send + Sync {
    fn secret(&self, namespace: &str, name: &str) -> Result<String, SecretError>;
}

impl<F> SecretSource for F
where
    F: Fn(&str, &str) -> Result<String, SecretError> + Send + Sync,
{
    fn secret(&self, namespace: &str, name: &str) -> Result<String, SecretError> {
        self(namespace, name)
    }
}

/// One secret that went into a resolved string, for masking: every copyable surface shows
/// `placeholder`, never `value`.
#[derive(Clone, PartialEq, Eq)]
pub struct Used {
    pub name: String,
    pub value: String,
    pub placeholder: String,
}

impl fmt::Debug for Used {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Used")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub enum ResolveError {
    Reference(Problem),
    Env(String),
    Secret { name: String, error: SecretError },
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reference(problem) => f.write_str(&problem.message),
            Self::Env(name) => write!(f, "configfs: environment variable {name} is not set"),
            Self::Secret { name, error } => write!(f, "configfs: secret {name}: {error}"),
        }
    }
}

impl std::error::Error for ResolveError {}

pub struct Resolver<'a> {
    /// Injected, since a GUI's environment lacks login-shell variables.
    pub env: &'a dyn Fn(&str) -> Option<String>,
    pub secrets: Option<&'a dyn SecretSource>,
    /// The owning module's, never taken from a file.
    pub namespace: &'a str,
}

impl Resolver<'_> {
    /// `text` with every reference substituted; a missing variable or secret fails naming it, never
    /// an empty value. Variables are not [`Used`].
    pub fn resolve(&self, text: &str) -> Result<(String, Vec<Used>), ResolveError> {
        let found = refs(text).map_err(ResolveError::Reference)?;
        let literal = |part: &str| part.replace("$${", "${");
        let mut out = String::new();
        let mut used = Vec::new();
        let mut last = 0;
        for reference in found {
            out.push_str(&literal(&text[last..reference.start]));
            last = reference.end;
            let name = reference.name;
            match reference.kind {
                RefKind::Env => {
                    out.push_str(&(self.env)(&name).ok_or(ResolveError::Env(name))?);
                }
                RefKind::Secret => {
                    let read = match self.secrets {
                        Some(source) => source.secret(self.namespace, &name),
                        None => Err(SecretError::Missing),
                    };
                    let value = match read {
                        Ok(value) => value,
                        Err(error) => return Err(ResolveError::Secret { name, error }),
                    };
                    out.push_str(&value);
                    used.push(Used {
                        placeholder: format!("${{secret:{name}}}"),
                        name,
                        value,
                    });
                }
            }
        }
        out.push_str(&literal(&text[last..]));
        Ok((out, used))
    }
}
