use gpui::{Bounds, Element, IntoElement, Pixels, Window};

use super::record;
use super::wrap::{Around, Wrapped};
use crate::style::Faded;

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

impl Around for Alpha {
    type Extra = ();

    fn prepaint(&mut self, _: Bounds<Pixels>, _: &mut Window) {}

    fn before_paint<E: Element>(&mut self, _: &E, _: Bounds<Pixels>, (): &(), _: &Window) {
        record::fade(self.0);
    }

    fn after_paint(&mut self) {
        record::unfade();
    }
}
