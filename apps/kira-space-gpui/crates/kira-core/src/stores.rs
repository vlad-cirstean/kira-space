//! App-wide stores that live as entities: one holder, so a view reaches each without a global of
//! its own.

use gpui::{App, AppContext as _, Context, Entity, Global};

/// The one `Entity<T>` of the app, kept for its life.
pub struct Shared<T: 'static>(Entity<T>);

impl<T: 'static> Global for Shared<T> {}

impl<T: 'static> Shared<T> {
    /// Keeps `entity`, replacing an earlier one.
    pub fn install(entity: Entity<T>, cx: &mut App) {
        cx.set_global(Self(entity));
    }

    /// The held entity, made and kept on first use.
    pub fn get_or_new(cx: &mut App, new: impl FnOnce(&mut Context<T>) -> T) -> Entity<T> {
        if let Some(held) = Self::try_get(cx) {
            return held;
        }
        let entity = cx.new(new);
        Self::install(entity.clone(), cx);
        entity
    }

    /// The store; panics before [`Shared::install`].
    pub fn get(cx: &App) -> Entity<T> {
        cx.global::<Self>().0.clone()
    }

    pub fn try_get(cx: &App) -> Option<Entity<T>> {
        cx.try_global::<Self>().map(|held| held.0.clone())
    }
}
