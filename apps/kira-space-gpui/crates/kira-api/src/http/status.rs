//! The one HTTP status chip: tone by class, meaning as tooltip.

use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::shared;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{tooltip_card, tooltip_of};
use kira_ui::tokens::colours;

fn hint(status: i64) -> kira_i18n::message::Message {
    match status {
        201 => shared::HTTP_STATUS_HINT_CODE201_TOOLTIP,
        202 => shared::HTTP_STATUS_HINT_CODE202_TOOLTIP,
        204 => shared::HTTP_STATUS_HINT_CODE204_TOOLTIP,
        301 => shared::HTTP_STATUS_HINT_CODE301_TOOLTIP,
        302 => shared::HTTP_STATUS_HINT_CODE302_TOOLTIP,
        304 => shared::HTTP_STATUS_HINT_CODE304_TOOLTIP,
        400 => shared::HTTP_STATUS_HINT_CODE400_TOOLTIP,
        401 => shared::HTTP_STATUS_HINT_CODE401_TOOLTIP,
        403 => shared::HTTP_STATUS_HINT_CODE403_TOOLTIP,
        404 => shared::HTTP_STATUS_HINT_CODE404_TOOLTIP,
        405 => shared::HTTP_STATUS_HINT_CODE405_TOOLTIP,
        408 => shared::HTTP_STATUS_HINT_CODE408_TOOLTIP,
        409 => shared::HTTP_STATUS_HINT_CODE409_TOOLTIP,
        413 => shared::HTTP_STATUS_HINT_CODE413_TOOLTIP,
        415 => shared::HTTP_STATUS_HINT_CODE415_TOOLTIP,
        422 => shared::HTTP_STATUS_HINT_CODE422_TOOLTIP,
        429 => shared::HTTP_STATUS_HINT_CODE429_TOOLTIP,
        500 => shared::HTTP_STATUS_HINT_CODE500_TOOLTIP,
        501 => shared::HTTP_STATUS_HINT_CODE501_TOOLTIP,
        502 => shared::HTTP_STATUS_HINT_CODE502_TOOLTIP,
        503 => shared::HTTP_STATUS_HINT_CODE503_TOOLTIP,
        504 => shared::HTTP_STATUS_HINT_CODE504_TOOLTIP,
        _ => family_hint(status),
    }
}

fn family_hint(status: i64) -> kira_i18n::message::Message {
    match status {
        100..200 => shared::HTTP_STATUS_HINT_INFORMATIONAL_TOOLTIP,
        200..300 => shared::HTTP_STATUS_HINT_CODE200_TOOLTIP,
        300..400 => shared::HTTP_STATUS_HINT_REDIRECTED_TOOLTIP,
        400..500 => shared::HTTP_STATUS_HINT_CLIENT_ERROR_TOOLTIP,
        500..600 => shared::HTTP_STATUS_HINT_SERVER_ERROR_TOOLTIP,
        _ => shared::HTTP_STATUS_HINT_UNKNOWN_TOOLTIP,
    }
}

pub(super) fn status_chip(
    testid: &'static str,
    status: i64,
    label: String,
    cx: &App,
) -> AnyElement {
    let (tone, colour) = match status {
        100..200 => ("info", colours::INFO),
        200..300 => ("ok", colours::OK),
        300..400 => ("warn", colours::WARN),
        _ => ("error", colours::ERROR),
    };
    let meaning = SharedString::from(t(cx, hint(status), &[]));
    let chip = div()
        .id(SharedString::from(format!("{testid}-chip")))
        .text_color(colour.hsla())
        .child(text(label))
        .tooltip(tooltip_of(tooltip_card(meaning)));
    mark(testid, chip).data("tone", tone).into_any_element()
}
