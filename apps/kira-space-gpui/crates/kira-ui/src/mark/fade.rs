use gpui::{App, Bounds, Element, GlobalElementId, IntoElement, Pixels, Window};

use super::record;
use crate::style::Faded;
use crate::wrap::{Around, Wrapped};

impl<E: IntoElement> IntoElement for Faded<E> {
    type Element = Fading<E::Element>;

    fn into_element(self) -> Self::Element {
        Wrapped {
            inner: self.element.into_element(),
            around: Alpha(self.alpha),
        }
    }
}

/// Tells the record the alpha while the inner element paints.
pub(super) type Fading<E> = Wrapped<E, Alpha>;

pub struct Alpha(f32);

impl<E: Element> Around<E> for Alpha {
    type Kept = ();
    type Extra = ();

    fn before_layout(&mut self, _: &mut E, _: Option<&GlobalElementId>, _: &mut Window) {}

    fn prepaint(&mut self, _: &E, _: Bounds<Pixels>, (): &(), _: &mut Window, _: &mut App) {}

    fn before_paint(&mut self, _: &E, _: Bounds<Pixels>, (): &(), _: &Window) {
        record::fade(self.0);
    }

    fn after_paint(&mut self, _: Bounds<Pixels>, (): &mut (), _: &mut Window, _: &mut App) {
        record::unfade();
    }
}
