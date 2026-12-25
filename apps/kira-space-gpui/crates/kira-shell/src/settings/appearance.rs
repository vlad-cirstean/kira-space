//! Settings > Appearance: the data font, row density, wrapping, row colouring, blame and dates.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use gpui_component::ActiveTheme as _;
use gpui_component::searchable_list::SearchableVec;
use gpui_component::select::{SelectEvent, SelectGroup, SelectState};
use kira_i18n::messages::catalog::{common, space, studio, theme, workbench};
use kira_ui::forms::field_legend;
use kira_ui::forms::{Choice, SelectSize, form_select};
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::model::{Appearance, AppearancePatch};

use super::draft::merged;
use super::muted;
use super::prelude::{Message, SettingsDraft, SettingsStore, default_settings, t};
use super::rows::{NumberField, SwitchRow, choice, edit, headed, range_error};

/// One on/off appearance setting.
struct Flag {
    testid: &'static str,
    name: &'static str,
    label: Message,
    description: Message,
    get: fn(&Appearance) -> bool,
    set: fn(&mut AppearancePatch, bool),
}

pub(super) const FONT_SIZE: (i64, i64) = (9, 24);
/// Row heights of the two densities, in pixels.
const ROW_PX: (f32, f32) = (22.0, 28.0);

/// The data font stacks offered, macOS first; each ends in `monospace`.
const FONTS: [&str; 15] = [
    "ui-monospace, Menlo, monospace",
    "Menlo, monospace",
    "'SF Mono', Menlo, monospace",
    "Monaco, monospace",
    "'Andale Mono', Menlo, monospace",
    "'PT Mono', Menlo, monospace",
    "'Courier New', Courier, monospace",
    "'JetBrains Mono', Menlo, monospace",
    "'Fira Code', Menlo, monospace",
    "'Source Code Pro', Menlo, monospace",
    "'IBM Plex Mono', Menlo, monospace",
    "'Cascadia Code', Menlo, monospace",
    "Hack, Menlo, monospace",
    "Inconsolata, Menlo, monospace",
    "'Roboto Mono', Menlo, monospace",
];

fn primary(stack: &str) -> &str {
    stack
        .split(',')
        .next()
        .unwrap_or(stack)
        .trim()
        .trim_matches(['\'', '"'])
}

/// The label of a stack: the system one is named, the others show their family.
fn label_of(stack: &str, cx: &App) -> SharedString {
    if stack == FONTS[0] {
        t(cx, theme::FONT_FAMILY_SYSTEM_LABEL, &[]).into()
    } else {
        primary(stack).to_owned().into()
    }
}

fn available(stack: &str, installed: &[String]) -> bool {
    stack == FONTS[0] || installed.iter().any(|f| f == primary(stack))
}

type Fonts = SelectState<SearchableVec<SelectGroup<Choice>>>;

pub(crate) struct AppearancePane {
    draft: Entity<SettingsDraft>,
    size: NumberField,
    fonts: Entity<Fonts>,
    installed: Vec<String>,
    /// Label to stack, for the rows of the select.
    stacks: Vec<(SharedString, String)>,
    /// The stack the select shows.
    shown: String,
    _subscriptions: Vec<Subscription>,
}

impl AppearancePane {
    pub(crate) fn new(
        draft: Entity<SettingsDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let size = NumberField::new(
            &draft,
            "settings-font-size",
            |value, cx| {
                range_error(
                    value,
                    FONT_SIZE.0,
                    FONT_SIZE.1,
                    workbench::SETTINGS_FONT_SIZE_RANGE_LABEL,
                    [("min", FONT_SIZE.0.into()), ("max", FONT_SIZE.1.into())],
                    cx,
                )
            },
            |p, value| p.appearance.get_or_insert_default().font_size = Some(value),
            |this: &mut Self| &mut this.size,
            window,
            cx,
        );
        let fonts = cx.new(|cx| SelectState::new(SearchableVec::new(Vec::new()), None, window, cx));
        let subscriptions = vec![
            cx.observe(&draft, |_, _, cx| cx.notify()),
            cx.subscribe(&fonts, Self::picked),
        ];
        Self {
            draft,
            size,
            fonts,
            installed: cx.text_system().all_font_names(),
            stacks: Vec::new(),
            shown: String::new(),
            _subscriptions: subscriptions,
        }
    }

    fn picked(
        &mut self,
        fonts: Entity<Fonts>,
        _: &SelectEvent<SearchableVec<SelectGroup<Choice>>>,
        cx: &mut Context<Self>,
    ) {
        let Some(label) = fonts.read(cx).selected_value().cloned() else {
            return;
        };
        if let Some((_, stack)) = self.stacks.iter().find(|(l, _)| *l == label) {
            let stack = stack.clone();
            self.write(cx, |p| p.font_family = Some(stack));
        }
    }

    fn write(&self, cx: &mut App, change: impl FnOnce(&mut AppearancePatch)) {
        edit(&self.draft, cx, |p| {
            change(p.appearance.get_or_insert_default())
        });
    }

    /// The select lists the installed stacks, then the others; a stored stack of neither is its
    /// own group.
    fn sync_fonts(&mut self, current: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown == current {
            return;
        }
        self.shown = current.to_owned();
        let (on, off): (Vec<&str>, Vec<&str>) = FONTS
            .iter()
            .partition(|stack| available(stack, &self.installed));
        let mut groups = Vec::new();
        let mut stacks = Vec::new();
        if !FONTS.contains(&current) {
            groups.push(
                SelectGroup::new(t(cx, theme::FONT_FAMILY_CURRENT_LABEL, &[]))
                    .item(Choice(current.to_owned().into())),
            );
            stacks.push((SharedString::from(current.to_owned()), current.to_owned()));
        }
        for (title, list) in [
            (theme::FONT_FAMILY_INSTALLED_LABEL, on),
            (theme::FONT_FAMILY_NOT_INSTALLED_LABEL, off),
        ] {
            let mut group = SelectGroup::new(t(cx, title, &[]));
            for stack in list {
                let label = label_of(stack, cx);
                group = group.item(Choice(label.clone()));
                stacks.push((label, stack.to_owned()));
            }
            groups.push(group);
        }
        let selected = stacks
            .iter()
            .find(|(_, s)| s == current)
            .map(|(label, _)| label.clone());
        self.stacks = stacks;
        self.fonts.update(cx, |state, cx| {
            state.set_items(SearchableVec::new(groups), window, cx);
            if let Some(selected) = selected {
                state.set_selected_value(&selected, window, cx);
            }
        });
    }

    fn switch(&self, field: Flag, current: &Appearance, cx: &mut Context<Self>) -> AnyElement {
        let Flag {
            testid,
            name,
            label,
            description,
            get,
            set,
        } = field;
        let on = get(current);
        let change = super::rows::writer(cx, move |this: &mut Self, on, cx| {
            this.write(cx, |p| set(p, on))
        });
        let weak = cx.weak_entity();
        let reset = move |_: &mut Window, cx: &mut App| {
            let value = get(&default_settings().appearance);
            weak.update(cx, |this, cx| this.write(cx, |p| set(p, value)))
                .ok();
        };
        SwitchRow {
            testid,
            reset_testid: format!("settings-reset-appearance-{name}"),
            label: t(cx, label, &[]),
            description: Some(t(cx, description, &[])),
            on,
            disabled: false,
            at_default: on == get(&default_settings().appearance),
        }
        .render(cx, change, reset)
    }

    fn font_family(
        &mut self,
        current: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_fonts(current, window, cx);
        let label = t(cx, theme::FONT_FAMILY_LABEL, &[]);
        let weak = cx.weak_entity();
        let reset = move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| {
                this.write(cx, |p| {
                    p.font_family = Some(default_settings().appearance.font_family);
                });
            })
            .ok();
        };
        let note = if available(current, &self.installed) {
            muted(t(cx, theme::FONT_FAMILY_DESCRIPTION, &[])).into_any_element()
        } else {
            let generic = current.rsplit(',').next().map(str::trim);
            let message = match generic {
                Some(g @ ("serif" | "monospace" | "sans-serif")) => t(
                    cx,
                    theme::FONT_FAMILY_UNAVAILABLE_FALLBACK_ERROR,
                    &[("fallback", g.to_owned().into())],
                ),
                _ => t(cx, theme::FONT_FAMILY_UNAVAILABLE_ERROR, &[]),
            };
            mark(
                "font-unavailable",
                div().text_color(colours::ERROR.hsla()).child(text(message)),
            )
            .into_any_element()
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_1))
            // The box takes its words' width, as the web's select.
            .child(div().flex().child(div().flex_none().child(form_select(
                "settings-font-family",
                &self.fonts,
                label.clone(),
                SelectSize::KiraLg,
                false,
                false,
                &[],
            ))))
            .child(mark(
                "font-preview",
                div()
                    // A missing font falls back to a monospace one, as the web's stack does.
                    .font_family(if available(current, &self.installed) {
                        primary(current).to_owned().into()
                    } else {
                        cx.theme().mono_font_family.clone()
                    })
                    .truncate()
                    .child(text(t(cx, theme::FONT_FAMILY_PREVIEW_LABEL, &[]))),
            ))
            .child(note);
        headed(
            label,
            "settings-reset-appearance-fontFamily",
            current == default_settings().appearance.font_family,
            cx,
            reset,
            body,
        )
    }
}

/// The preview's fixed column widths.
const GUTTER_W: f32 = 36.0;
const ID_W: f32 = 150.0;

/// Two sample rows at the chosen density; sample data, not wording.
fn preview(height: f32, data_font: SharedString) -> impl IntoElement {
    let cell = move |width: Option<f32>, value: &'static str| {
        let el = div()
            .h(px(height))
            .flex()
            .items_center()
            .truncate()
            .px(px(lengths::S_4))
            .border_r_1()
            .edge()
            .child(text(value));
        match width {
            Some(width) => el.flex_none().w(px(width)),
            None => el.flex_1(),
        }
    };
    let head = div()
        .flex()
        .border_b_1()
        .edge()
        .bg(colours::BG_ELEVATED.hsla())
        .text_scale(TextSize::Sm)
        .text_color(colours::FG_MUTED.hsla())
        .child(cell(Some(GUTTER_W), ""))
        .child(cell(Some(ID_W), "id"))
        .child(cell(None, "email"));
    let row = |number: &'static str, id: &'static str, email: &'static str| {
        let gutter = cell(Some(GUTTER_W), number)
            .justify_end()
            .bg(colours::BG_ELEVATED.hsla())
            .text_scale(TextSize::Sm)
            .text_color(colours::FG_SUBTLE.hsla());
        div()
            .flex()
            .font_family(data_font.clone())
            .text_scale(TextSize::Md)
            .child(gutter)
            .child(cell(Some(ID_W), id))
            .child(cell(None, email))
    };
    let rows = div()
        .flex()
        .flex_col()
        .rounded(px(lengths::RADIUS))
        .overflow_hidden()
        .child(head)
        .child(row("1", "c1d0-88ae", "rowan.brooks@example.com"))
        .child(
            row("2", "7f2b-19cd", "amari.osei@example.com")
                .border_t_1()
                .edge(),
        );
    mark("row-density-preview", rows).font_data()
}

impl Render for AppearancePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = merged(&SettingsStore::get(cx), &self.draft.read(cx).patch).appearance;
        let defaults = default_settings().appearance;
        self.size.show(current.font_size, window, cx);
        let family = self.font_family(&current.font_family, window, cx);

        let weak = cx.weak_entity();
        let reset_size = move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| {
                this.size.reshow();
                this.write(cx, |p| {
                    p.font_size = Some(default_settings().appearance.font_size)
                });
            })
            .ok();
        };
        let size_help = t(
            cx,
            workbench::SETTINGS_FONT_SIZE_RANGE_LABEL,
            &[("min", FONT_SIZE.0.into()), ("max", FONT_SIZE.1.into())],
        );
        let size = headed(
            t(cx, workbench::SETTINGS_FONT_SIZE_LABEL, &[]),
            "settings-reset-appearance-fontSize",
            current.font_size == defaults.font_size,
            cx,
            reset_size,
            div()
                .w(px(96.0))
                .child(self.size.render(Some(size_help), cx)),
        );

        let weak = cx.weak_entity();
        let reset_density = move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| {
                this.write(cx, |p| {
                    p.row_density = Some(default_settings().appearance.row_density)
                });
            })
            .ok();
        };
        let weak = cx.weak_entity();
        let density_choice = choice(
            "settings-appearance-rowDensity",
            &[
                ("compact", workbench::SETTINGS_ROW_COMPACT_OPTION),
                ("comfortable", workbench::SETTINGS_ROW_COMFORTABLE_OPTION),
            ],
            &current.row_density,
            cx,
            move |value, cx| {
                weak.update(cx, |this, cx| {
                    this.write(cx, |p| p.row_density = Some(value.to_owned()));
                })
                .ok();
            },
        );
        let height = if current.row_density == "compact" {
            ROW_PX.0
        } else {
            ROW_PX.1
        };
        let density = headed(
            t(cx, workbench::SETTINGS_ROW_HEIGHT_LABEL, &[]),
            "settings-reset-appearance-rowDensity",
            current.row_density == defaults.row_density,
            cx,
            reset_density,
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_2))
                .child(density_choice)
                .child(muted(t(
                    cx,
                    space::SETTINGS_APPEARANCE_ROW_DENSITY_DESCRIPTION,
                    &[],
                )))
                .child(preview(height, cx.theme().mono_font_family.clone())),
        );

        let weak = cx.weak_entity();
        let reset_dates = move |_: &mut Window, cx: &mut App| {
            weak.update(cx, |this, cx| {
                this.write(cx, |p| {
                    p.date_format = Some(default_settings().appearance.date_format)
                });
            })
            .ok();
        };
        let weak = cx.weak_entity();
        let dates_choice = choice(
            "settings-date-format",
            &[
                (
                    "relative",
                    space::SETTINGS_APPEARANCE_COMMIT_DATE_RELATIVE_OPTION,
                ),
                (
                    "absolute",
                    space::SETTINGS_APPEARANCE_COMMIT_DATE_ABSOLUTE_OPTION,
                ),
            ],
            &current.date_format,
            cx,
            move |value, cx| {
                weak.update(cx, |this, cx| {
                    this.write(cx, |p| p.date_format = Some(value.to_owned()));
                })
                .ok();
            },
        );
        let commit_date = t(cx, space::SETTINGS_APPEARANCE_COMMIT_DATE_LABEL, &[]);
        let dates = headed(
            commit_date,
            "settings-reset-appearance-dateFormat",
            current.date_format == defaults.date_format,
            cx,
            reset_dates,
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .child(dates_choice)
                .child(muted(t(
                    cx,
                    space::SETTINGS_APPEARANCE_COMMIT_DATE_DESCRIPTION,
                    &[],
                ))),
        );

        let wrap = self.switch(
            Flag {
                testid: "settings-word-wrap",
                name: "wordWrap",
                label: workbench::SETTINGS_WORD_WRAP_LABEL,
                description: space::SETTINGS_APPEARANCE_WORD_WRAP_DESCRIPTION,
                get: |a| a.word_wrap,
                set: |p, on| p.word_wrap = Some(on),
            },
            &current,
            cx,
        );
        let coloring = self.switch(
            Flag {
                testid: "settings-row-coloring",
                name: "rowColoring",
                label: studio::SETTINGS_APPEARANCE_ROW_COLORING_LABEL,
                description: studio::SETTINGS_APPEARANCE_ROW_COLORING_DESCRIPTION,
                get: |a| a.row_coloring,
                set: |p, on| p.row_coloring = Some(on),
            },
            &current,
            cx,
        );
        let blame = self.switch(
            Flag {
                testid: "settings-inline-blame",
                name: "inlineBlame",
                label: space::SETTINGS_APPEARANCE_INLINE_BLAME_LABEL,
                description: space::SETTINGS_APPEARANCE_INLINE_BLAME_DESCRIPTION,
                get: |a| a.inline_blame,
                set: |p, on| p.inline_blame = Some(on),
            },
            &current,
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_4))
            .child(field_legend(t(cx, common::TYPOGRAPHY_LABEL, &[])))
            .child(family)
            .child(size)
            .child(density)
            .child(wrap)
            .child(coloring)
            .child(blame)
            .child(dates)
    }
}
