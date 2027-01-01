//! Drops bad list items instead of failing the whole file.

use serde_json::Value as Json;

use crate::Problem;

/// The pointer of the droppable item a problem's path falls in.
type Element = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;
/// A valid value for a dropped item's place, so later items keep their pointers and lines. The
/// second argument counts drops from 0.
type StandIn = Box<dyn Fn(&Json, usize) -> Json + Send + Sync>;

pub struct Skip {
    pub element: Element,
    pub stand_in: StandIn,
    /// The most items dropped; one more problem fails the file.
    pub max: usize,
}

/// One dropped item and the first problem found in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Skipped {
    pub pointer: String,
    pub value: Json,
    pub problem: Problem,
}

#[cfg(test)]
mod tests;
