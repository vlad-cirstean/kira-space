//! The cache key of one method call: subsystem, method, arguments.

use std::fmt;

use kira_wire::{Json, Method};
use serde::Serialize;
use swr_core::{IntoSegment as _, Segment};

/// Names one call and its cached answer. Its segments are subsystem, method and arguments, so a
/// [`Prefix`] reaches one method or one subsystem.
pub struct Key<A, R> {
    method: Method<A, R>,
    args: Json,
}

impl<A: Serialize, R> Key<A, R> {
    pub fn new(method: Method<A, R>, args: &A) -> Result<Self, serde_json::Error> {
        Ok(Self {
            method,
            args: serde_json::to_value(args)?,
        })
    }
}

impl<A, R> Key<A, R> {
    pub fn method(&self) -> Method<A, R> {
        self.method
    }

    pub(crate) fn args(&self) -> &Json {
        &self.args
    }

    pub(crate) fn segments(&self) -> Vec<Segment> {
        let mut segments = Prefix::method(self.method).segments();
        segments.push(self.args.to_string().into_segment());
        segments
    }
}

impl<A, R> Clone for Key<A, R> {
    fn clone(&self) -> Self {
        Self {
            method: self.method,
            args: self.args.clone(),
        }
    }
}

/// Arguments may hold secrets, so only the method is printed.
impl<A, R> fmt::Debug for Key<A, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Key({})", self.method.name())
    }
}

/// The leading segments of the keys to invalidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefix(Vec<String>);

impl Prefix {
    /// Every method of one bound service, `TabsService`.
    pub fn service(name: &str) -> Self {
        Self(vec![name.to_owned()])
    }

    pub(crate) fn segments(&self) -> Vec<Segment> {
        self.0
            .iter()
            .map(|part| part.as_str().into_segment())
            .collect()
    }

    /// The wire name `named` reads.
    pub(crate) fn name(&self) -> String {
        self.0.join(".")
    }

    /// A service (`"TabsService"`) or one method (`"TabsService.List"`) by its wire name.
    pub fn named(name: &str) -> Self {
        Self(name.split('.').map(str::to_owned).collect())
    }

    /// The answer of `name` for one task: the key of a method whose only argument is `{taskId}`.
    pub(crate) fn task(name: &str, task_id: &str) -> Self {
        let args = serde_json::json!([{ "taskId": task_id }]).to_string();
        let mut parts = Self::named(name).0;
        parts.push(args);
        Self(parts)
    }

    /// Every argument list of one method.
    pub fn method<A, R>(method: Method<A, R>) -> Self {
        Self(method.name().split('.').map(str::to_owned).collect())
    }
}
