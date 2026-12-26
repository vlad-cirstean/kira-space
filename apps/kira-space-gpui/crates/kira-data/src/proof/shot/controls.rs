//! The title bar's screenshot button, its menu and the strip that reports a run.

use gpui::{AnyElement, App, Entity, IntoElement, ParentElement as _, Pixels, Point, Window};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::view::overlays::open_named_menu_ending;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, studio};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, SplitButton, action_button, alert, split_button_at,
};
use kira_ui::overlay::{NoteLine, tooltip_card};
use kira_ui::tokens::colours;
use kira_ui::{IconSize, mark, text};

use super::run::{Mode, Outcome, ShotRun, Source, copied_words, saved_words};
use crate::view::{say, say_with};

/// What a press needs from the window: its state now.
type Read = std::rc::Rc<dyn Fn(&mut App) -> Option<Source>>;

fn start(run: &Entity<ShotRun>, mode: Mode, read: &Read, window: &mut Window, cx: &mut App) {
    let Some(source) = read(cx) else {
        return;
    };
    run.update(cx, |run, cx| run.start(mode, source, window, cx));
}

fn entry(testid: &'static str, label: impl Into<gpui::SharedString>, icon: &'static str) -> Entry {
    let mut entry = Entry::new(testid, label.into(), icon);
    entry.test_id = Some(testid.into());
    entry
}

fn menu(run: &Entity<ShotRun>, read: &Read, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
    run.update(cx, ShotRun::read_location);
    let state = run.read(cx);
    let multi = state.multi_image == Some(true);
    let location = state.location.clone();
    let item = |testid, label: gpui::SharedString, icon, mode: Mode| {
        let (run, read) = (run.clone(), read.clone());
        let window_handle = window.window_handle();
        MenuItem::item(entry(testid, label, icon), move |cx| {
            let (run, read) = (run.clone(), read.clone());
            cx.defer(move |cx| {
                window_handle
                    .update(cx, |_, window, cx| start(&run, mode, &read, window, cx))
                    .ok();
            });
        })
    };
    let mut items = vec![item(
        "proof-shot-copy",
        say(studio::PROOF_SHOT_COPY_LABEL, cx),
        "copy",
        Mode::Copy,
    )];
    if multi {
        items.push(item(
            "proof-shot-save-all",
            say(studio::PROOF_SHOT_SAVE_ALL_LABEL, cx),
            "save-all",
            Mode::SaveAll,
        ));
    }
    items.push(MenuItem::Separator);
    let line = |text: gpui::SharedString, colour| NoteLine { text, colour };
    let mut lines = vec![line(
        say(studio::API_SAVE_REQUEST_TARGET_LABEL, cx),
        colours::FG_MUTED,
    )];
    if let Some(location) = &location {
        lines.push(line(location.path.clone().into(), colours::FG));
        if !location.custom {
            let option = say(common::STATE_DEFAULT_OPTION, cx);
            lines.push(line(option, colours::FG_MUTED));
        } else if !location.exists {
            let missing = say(studio::PROOF_SHOT_LOCATION_MISSING_STATUS, cx);
            lines.push(line(missing, colours::ERROR));
        }
    }
    items.push(MenuItem::Note {
        testid: "proof-shot-location".into(),
        lines,
    });
    let choose = run.clone();
    items.push(MenuItem::item(
        entry(
            "proof-shot-location-choose",
            say(studio::PROOF_SHOT_LOCATION_CHOOSE_LABEL, cx),
            "folder",
        ),
        move |cx| choose.update(cx, ShotRun::choose_location),
    ));
    if location.is_some_and(|l| l.custom) {
        let reset = run.clone();
        items.push(MenuItem::item(
            entry(
                "proof-shot-location-reset",
                say(studio::PROOF_SHOT_LOCATION_RESET_LABEL, cx),
                "discard",
            ),
            move |cx| reset.update(cx, ShotRun::reset_location),
        ));
    }
    open_named_menu_ending(window, at, "proof-shot-menu", items, cx);
}

impl ShotRun {
    /// Copy every tab where the clipboard holds several images, else save them.
    pub(in super::super) fn button(
        run: &Entity<Self>,
        tabs: bool,
        read: impl Fn(&mut App) -> Option<Source> + 'static,
        cx: &App,
    ) -> SplitButton {
        let state = run.read(cx);
        let copies = state.multi_image == Some(true);
        let (mode, name, label, glyph) = if copies {
            (
                Mode::CopyAll,
                "copyAll",
                studio::PROOF_SHOT_COPY_ALL_LABEL,
                "copy",
            )
        } else {
            (
                Mode::SaveAll,
                "saveAll",
                studio::PROOF_SHOT_SAVE_ALL_LABEL,
                "device-camera",
            )
        };
        let tip = match (copies, &state.location) {
            (true, _) => say(studio::PROOF_SHOT_COPY_ALL_TOOLTIP, cx),
            (false, Some(location)) => say_with(
                studio::PROOF_SHOT_SAVE_ALL_TOOLTIP,
                &[("path", Arg::from(location.path.as_str()))],
                cx,
            )
            .into(),
            (false, None) => say(studio::PROOF_SHOT_SAVE_ALL_NO_PATH_TOOLTIP, cx),
        };
        let read: Read = std::rc::Rc::new(read);
        let (press_run, press_read) = (run.clone(), read.clone());
        let main = action_button("proof-shot")
            .icon(glyph)
            .icon_size(f32::from(IconSize::Md.px()))
            .label(say(label, cx))
            .variant(ButtonVariant::Title)
            .size(ButtonSize::TitleLabelled)
            .data("mode", name)
            .pending(state.running())
            .disabled(!tabs || state.multi_image.is_none())
            .tooltip(tooltip_card(tip))
            .on_press(move |window, cx| start(&press_run, mode, &press_read, window, cx));
        let menu_run = run.clone();
        split_button_at(
            main,
            "proof-shot-more",
            say(studio::PROOF_SHOT_MORE_ARIA, cx),
            move |drawn, window, cx| menu(&menu_run, &read, drawn.bottom_left(), window, cx),
        )
    }

    pub(in super::super) fn strip(run: &Entity<Self>, cx: &App) -> Option<AnyElement> {
        let (tone, variant, words) = match run.read(cx).outcome.as_ref()? {
            Outcome::Saved { count, path, .. } => {
                ("saved", AlertVariant::Info, saved_words(*count, path, cx))
            }
            Outcome::Copied(count) => ("copied", AlertVariant::Info, copied_words(*count, cx)),
            Outcome::Failed(why) => ("error", AlertVariant::Error, why.clone()),
        };
        let mut actions = gpui::div().flex();
        use gpui::Styled as _;
        if tone == "saved" {
            let run = run.clone();
            actions = actions.child(
                action_button("proof-shot-reveal")
                    .label(say(common::ACTION_REVEAL_LABEL, cx))
                    .variant(ButtonVariant::Ghost)
                    .on_press(move |_, cx| run.update(cx, ShotRun::reveal)),
            );
        }
        let dismiss = run.clone();
        actions = actions.child(
            action_button("proof-shot-status-dismiss")
                .label(say(common::ACTION_DISMISS_LABEL, cx))
                .variant(ButtonVariant::Ghost)
                .on_press(move |_, cx| dismiss.update(cx, ShotRun::dismiss)),
        );
        let strip = alert(variant)
            .strip(true)
            .child(text(words))
            .action(actions);
        Some(
            mark("proof-shot-status", strip)
                .data("tone", tone)
                .into_any_element(),
        )
    }
}
