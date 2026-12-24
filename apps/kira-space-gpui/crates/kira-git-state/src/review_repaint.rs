//! What a local review write tells every open review surface to draw again. Keyed by repository
//! and branch, so a subscriber ignores the rest.

use gpui::{App, AppContext as _, Entity, EventEmitter, Global};

/// Which text the marks sit on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkScope {
    Commit,
    Working,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Repaint {
    Mark {
        scope: MarkScope,
        repo_id: String,
        branch: String,
        paths: Vec<String>,
    },
    Comments {
        repo_id: String,
        branch: String,
    },
}

pub struct ReviewRepaint;

impl EventEmitter<Repaint> for ReviewRepaint {}

struct Bus(Entity<ReviewRepaint>);

impl Global for Bus {}

impl ReviewRepaint {
    /// The entity to subscribe to.
    pub fn bus(cx: &mut App) -> Entity<Self> {
        if let Some(bus) = cx.try_global::<Bus>() {
            return bus.0.clone();
        }
        let entity = cx.new(|_| Self);
        cx.set_global(Bus(entity.clone()));
        entity
    }

    pub fn emit(repaint: Repaint, cx: &mut App) {
        Self::bus(cx).update(cx, |_, cx| cx.emit(repaint));
    }
}
