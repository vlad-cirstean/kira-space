//! The kind of secret a ciphertext was sealed for, used as additional data so it opens only for its
//! column kind.
//!
//! The names are a storage format: changing one orphans every secret under it, as changing the
//! envelope prefix does.

use kira_service::ServiceError;

use crate::cipher::ENVELOPE_PREFIX;

macro_rules! scopes {
    ($($(#[$meta:meta])* $scope:ident = $name:literal,)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Scope {
            $($(#[$meta])* $scope,)+
        }

        impl Scope {
            pub const ALL: &[Scope] = &[$(Scope::$scope),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Scope::$scope => $name,)+
                }
            }
        }
    };
}

scopes! {
    Connection = "connection",
    Variable = "variable",
    VariableHistory = "variable-history",
    /// A connection's correlation key for masking.
    MaskKey = "mask-key",
    /// The whole connection URI.
    ConnectionUri = "connection-uri",
    /// A secret parameter of a custom script.
    ScriptParam = "script-param",
    /// A credential an agent setting references.
    AgentCredential = "agent-credential",
    /// The values a background run masks its output with, for the run's life.
    RunMask = "run-mask",
}

impl Scope {
    /// A stored scope name; an unknown one is a caller bug.
    pub fn parse(name: &str) -> Result<Self, ServiceError> {
        Self::ALL
            .iter()
            .copied()
            .find(|scope| scope.as_str() == name)
            .ok_or_else(|| ServiceError::contract(format!("{name:?} is not a known secret scope")))
    }

    /// The name qualified by the envelope prefix, so a later format does not authenticate this one.
    pub(crate) fn aad(self) -> Vec<u8> {
        format!("{ENVELOPE_PREFIX}{}", self.as_str()).into_bytes()
    }
}
