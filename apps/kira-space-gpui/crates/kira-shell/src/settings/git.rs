//! Settings > Git: the protected branches, the fetch interval, the git binary and the graph font.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use kira_i18n::messages::catalog::{common, space};
use kira_ui::forms::field_legend;
use kira_ui::forms::{form_input, form_textarea};
use kira_ui::tokens::lengths;
use kira_wire::model::{GitPatch, GitSettings};

use super::appearance::FONT_SIZE;
use super::draft::merged;
use super::muted;
use super::prelude::{Message, SettingsDraft, SettingsStore, default_settings, t};
use super::rows::{NumberField, edit, headed, range_error, resetter};

const FETCH_MINUTES: (i64, i64) = (0, 1440);

fn defaults() -> GitSettings {
    default_settings().git
}

fn write(draft: &Entity<SettingsDraft>, cx: &mut gpui::App, change: impl FnOnce(&mut GitPatch)) {
    edit(draft, cx, |p| change(p.git.get_or_insert_default()));
}

fn branches(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(crate) struct GitPane {
    draft: Entity<SettingsDraft>,
    protected: Entity<TextareaState>,
    path: Entity<InputState>,
    interval: NumberField,
    font: NumberField,
    /// Text a reset puts back; setting it needs the window.
    branches_reset: Option<Vec<String>>,
    path_reset: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl GitPane {
    pub(crate) fn new(
        draft: Entity<SettingsDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let current = merged(&SettingsStore::get(cx), &draft.read(cx).patch).git;
        let example = t(cx, space::SETTINGS_GIT_PROTECTED_EXAMPLE, &[]);
        let text = current.protected_branches.join("\n");
        let protected = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 10)
                .placeholder(example)
                .default_value(text)
        });
        let path = cx.new(|cx| InputState::new(window, cx).default_value(current.git_path.clone()));
        let interval = NumberField::new(
            &draft,
            "settings-git-fetch-auto-interval",
            |value, cx| {
                range_error(
                    value,
                    FETCH_MINUTES.0,
                    FETCH_MINUTES.1,
                    space::SETTINGS_GIT_FETCH_RANGE_ERROR,
                    [
                        ("min", FETCH_MINUTES.0.into()),
                        ("max", FETCH_MINUTES.1.into()),
                    ],
                    cx,
                )
            },
            |p, value| p.git.get_or_insert_default().fetch_auto_interval_minutes = Some(value),
            |this: &mut Self| &mut this.interval,
            window,
            cx,
        );
        let font = NumberField::new(
            &draft,
            "settings-git-graphFontSize",
            |value, cx| match value {
                // Follows the appearance font size.
                Some(0) => None,
                value => range_error(
                    value,
                    FONT_SIZE.0,
                    FONT_SIZE.1,
                    space::SETTINGS_GIT_GRAPH_FONT_RANGE_ERROR,
                    [("min", FONT_SIZE.0.into()), ("max", FONT_SIZE.1.into())],
                    cx,
                ),
            },
            |p, value| p.git.get_or_insert_default().graph_font_size = Some(value),
            |this: &mut Self| &mut this.font,
            window,
            cx,
        )
        .empty_means(0);
        let subscriptions = vec![
            cx.observe(&draft, |_, _, cx| cx.notify()),
            cx.subscribe(&protected, |this, area, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let lines = branches(&area.read(cx).value());
                    write(&this.draft, cx, |p| p.protected_branches = Some(lines));
                }
            }),
            cx.subscribe(&path, |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let path = input.read(cx).value().to_string();
                    write(&this.draft, cx, |p| p.git_path = Some(path));
                }
            }),
        ];
        Self {
            draft,
            protected,
            path,
            interval,
            font,
            branches_reset: None,
            path_reset: None,
            _subscriptions: subscriptions,
        }
    }

    fn set(title: Message, cx: &Context<Self>) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .child(field_legend(t(cx, title, &[])))
    }
}

impl Render for GitPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(lines) = self.branches_reset.take() {
            let text = lines.join("\n");
            self.protected
                .update(cx, |area, cx| area.set_value(text, window, cx));
            write(&self.draft, cx, |p| p.protected_branches = Some(lines));
        }
        if let Some(path) = self.path_reset.take() {
            let text = path.clone();
            self.path
                .update(cx, |input, cx| input.set_value(text, window, cx));
            write(&self.draft, cx, |p| p.git_path = Some(path));
        }
        let current = merged(&SettingsStore::get(cx), &self.draft.read(cx).patch).git;
        let defaults = defaults();
        self.interval
            .show(current.fetch_auto_interval_minutes, window, cx);
        self.font.show(current.graph_font_size, window, cx);
        let help = |message, cx: &gpui::App| Some(t(cx, message, &[]));

        let reset = resetter(cx, self::defaults, |this: &mut Self, d, cx| {
            this.branches_reset = Some(d.protected_branches);
            cx.notify();
        });
        let protected: AnyElement = headed(
            t(cx, space::SETTINGS_GIT_PROTECTED_LABEL, &[]),
            "settings-reset-git-protectedBranches",
            current.protected_branches == defaults.protected_branches,
            cx,
            reset,
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .child(form_textarea(
                    "settings-git-protected-branches",
                    &self.protected,
                ))
                .child(muted(t(cx, space::SETTINGS_GIT_PROTECTED_DESCRIPTION, &[]))),
        );
        let reset = resetter(cx, self::defaults, |this: &mut Self, d, cx| {
            this.interval.reshow();
            write(&this.draft, cx, |p| {
                p.fetch_auto_interval_minutes = Some(d.fetch_auto_interval_minutes);
            });
        });
        let interval = headed(
            t(cx, space::SETTINGS_GIT_FETCH_INTERVAL_LABEL, &[]),
            "settings-reset-git-fetchAutoIntervalMinutes",
            current.fetch_auto_interval_minutes == defaults.fetch_auto_interval_minutes,
            cx,
            reset,
            self.interval
                .render(help(space::SETTINGS_GIT_FETCH_INTERVAL_DESCRIPTION, cx), cx),
        );
        let reset = resetter(cx, self::defaults, |this: &mut Self, d, cx| {
            this.path_reset = Some(d.git_path);
            cx.notify();
        });
        let path = headed(
            t(cx, space::SETTINGS_GIT_GIT_PATH_LABEL, &[]),
            "settings-reset-git-gitPath",
            current.git_path == defaults.git_path,
            cx,
            reset,
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .child(form_input("settings-git-path", &self.path))
                .child(muted(t(cx, space::SETTINGS_GIT_GIT_PATH_DESCRIPTION, &[]))),
        );
        let reset = resetter(cx, self::defaults, |this: &mut Self, d, cx| {
            this.font.reshow();
            write(&this.draft, cx, |p| {
                p.graph_font_size = Some(d.graph_font_size)
            });
        });
        let font = headed(
            t(cx, space::SETTINGS_GIT_GRAPH_FONT_LABEL, &[]),
            "settings-reset-git-graphFontSize",
            current.graph_font_size == defaults.graph_font_size,
            cx,
            reset,
            self.font
                .render(help(space::SETTINGS_GIT_GRAPH_FONT_DESCRIPTION, cx), cx),
        );
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_4))
            .child(
                Self::set(space::SETTINGS_GIT_REMOTE_TITLE, cx)
                    .child(muted(t(cx, space::SETTINGS_GIT_REMOTE_DESCRIPTION, &[])))
                    .child(protected)
                    .child(interval)
                    .child(path),
            )
            .child(Self::set(common::GRAPH_LABEL, cx).child(font))
    }
}
