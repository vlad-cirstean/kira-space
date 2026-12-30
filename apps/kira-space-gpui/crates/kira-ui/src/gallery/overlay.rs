//! Gallery page of the `overlay` family: every widget in every state, drawn in place with
//! `inline` where the widget is a window layer. Copy here is placeholder text of the gallery.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, point, px,
};
use gpui_component::input::InputState;

use crate::controls::focus_for;
use crate::controls::{ActionButton, ButtonVariant, action_button};
use crate::mark::{mark, text};
use crate::overlay::autocomplete::{Completion, autocomplete};
use crate::overlay::confirm::{Tone, confirm};
use crate::overlay::dialog::{DialogSize, dialog};
use crate::overlay::float::{Draft, Order, Place, Press, float};
use crate::overlay::layers::FocusReturn;
use crate::overlay::list_panel::list_panel;
use crate::overlay::menu::{MenuEntry, RadioRow, Row, context_menu, menu};
use crate::overlay::palette::{PaletteItem, PaletteQuery, palette};
use crate::overlay::popover::point_popover;
use crate::overlay::prompt::text_prompt;
use crate::overlay::surface::{Surface as _, side_sheet};
use crate::overlay::toast::{ToastData, ToastKind, toast};
use crate::overlay::tooltip::{
    DelayedCard as _, focus_carded, hover_card, pointed_tip, tooltip_card,
};
use crate::overlay::{Callback, window_escape};
use crate::panel::{ToolbarKind, toolbar};
use crate::scale::{Height, Width};
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};

/// Every public overlay widget, by its type name. A test fails when one has no section below.
pub const WIDGETS: &[&str] = &[
    "Autocomplete",
    "Confirm",
    "ContextMenu",
    "Dialog",
    "Float",
    "FocusCarded",
    "ListPanel",
    "Menu",
    "Palette",
    "PointPopover",
    "SideSheet",
    "TextPrompt",
    "Toast",
    "TooltipCard",
];

/// What the page has open over itself, one at a time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Open {
    Dialog,
    DialogDanger,
    Confirm(usize),
    Prompt,
    Context,
    Menu,
    LongMenu,
    /// A popover of each [`Draft`].
    Draft(usize),
    PointedTip,
}

impl Open {
    /// A modal makes the rest of the page inert, as on the web: it leaves the accessibility tree.
    fn modal(self) -> bool {
        !matches!(
            self,
            Self::Context | Self::Menu | Self::LongMenu | Self::Draft(_) | Self::PointedTip
        )
    }
}

pub struct OverlayGallery {
    prompt: Entity<InputState>,
    query: PaletteQuery,
    open: Option<Open>,
    opener: FocusReturn,
    toasts: Vec<ToastData>,
    show_hidden: bool,
    show_sizes: bool,
    sort: Option<&'static str>,
}

/// A dialog-outline button, as the web gallery draws its openers.
fn opener(testid: impl Into<SharedString>, label: impl Into<SharedString>) -> ActionButton {
    action_button(testid)
        .label(label)
        .variant(ButtonVariant::Dialog)
}

impl OverlayGallery {
    pub fn new(window: &mut Window, cx: &mut App) -> Entity<Self> {
        let prompt = cx.new(|cx| InputState::new(window, cx).default_value("Release notes"));
        let query = PaletteQuery::new("Type a command", window, cx);
        // The page shows every toast at once, so it keeps a plain list, not the capped queue.
        let toasts = vec![
            ToastData::new(ToastKind::Ok, "Copied name").ttl_ms(None),
            ToastData::new(ToastKind::Error, "Couldn’t save")
                .description("The file is read-only.")
                .action("Retry")
                .ttl_ms(None),
            ToastData::new(ToastKind::Info, "Fetching…").pending(),
            ToastData::new(ToastKind::Warn, "Update waiting").ttl_ms(None),
        ]
        .into_iter()
        .zip(1..)
        .map(|(mut data, id)| {
            data.id = id;
            data
        })
        .collect();
        cx.new(|_| Self {
            prompt,
            query,
            open: None,
            opener: FocusReturn::default(),
            toasts,
            show_hidden: true,
            show_sizes: false,
            sort: Some("name"),
        })
    }

    /// A press handler that opens `what` and remembers the focused opener.
    fn opens(this: &Entity<Self>, what: Open) -> impl Fn(&mut Window, &mut App) + 'static {
        let this = this.clone();
        move |window, cx| {
            let back = FocusReturn::capture(window, cx);
            this.update(cx, |gallery, cx| {
                gallery.open = Some(what);
                gallery.opener = back;
                cx.notify();
            });
        }
    }

    /// Closes whatever is open and gives the focus back to its opener.
    fn closes(this: &Entity<Self>) -> Callback {
        let this = this.clone();
        std::rc::Rc::new(move |window, cx| {
            let back = this.update(cx, |gallery, cx| {
                gallery.open = None;
                cx.notify();
                std::mem::take(&mut gallery.opener)
            });
            back.restore(window, cx, |_, _| {});
        })
    }
}

fn section(name: &str, children: Vec<AnyElement>) -> AnyElement {
    mark(
        format!("gallery-{name}"),
        div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_3))
            .child(
                div()
                    .text_scale(TextSize::Lg)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(name.to_owned())),
            )
            .children(children),
    )
    .into_any_element()
}

fn row(children: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap(px(lengths::S_4))
        .children(children)
        .into_any_element()
}

/// The menu rows; each toggle writes the page's state, which the next open shows.
fn items(this: &Entity<OverlayGallery>, gallery: &OverlayGallery) -> Vec<MenuEntry> {
    let set = |on: bool, f: fn(&mut OverlayGallery, bool)| {
        let this = this.clone();
        move |_: &mut Window, cx: &mut App| this.update(cx, |gallery, _| f(gallery, !on))
    };
    let sort = |value: Option<&'static str>| {
        let this = this.clone();
        move |_: &mut Window, cx: &mut App| this.update(cx, |gallery, _| gallery.sort = value)
    };
    vec![
        MenuEntry::Label("Open".into()),
        MenuEntry::item(
            Row::new("open", "Open").icon("file").shortcut("⌘O"),
            |_, _| {},
        ),
        MenuEntry::item(
            Row::new("rename", "Rename").detail("Changes the file on disk"),
            |_, _| {},
        ),
        MenuEntry::item(
            Row::new("locked", "Delete")
                .disabled(true)
                .hint("The file is open in a tab."),
            |_, _| {},
        )
        .danger(),
        MenuEntry::Separator,
        MenuEntry::checkbox(
            Row::new("hidden", "Show hidden files"),
            gallery.show_hidden,
            set(gallery.show_hidden, |g, on| g.show_hidden = on),
        ),
        MenuEntry::checkbox(
            Row::new("sizes", "Show sizes"),
            gallery.show_sizes,
            set(gallery.show_sizes, |g, on| g.show_sizes = on),
        ),
        MenuEntry::radio(
            "sort",
            gallery.sort,
            vec![
                RadioRow::option(
                    Row::new("sort-name", "Name"),
                    Some("name"),
                    sort(Some("name")),
                ),
                RadioRow::option(
                    Row::new("sort-colour", "Colour").swatch(colours::ACCENT),
                    Some("colour"),
                    sort(Some("colour")),
                ),
                RadioRow::Separator,
                RadioRow::option(Row::new("sort-none", "None"), None, sort(None)),
            ],
        ),
        MenuEntry::submenu(
            Row::new("copy", "Copy as"),
            vec![
                MenuEntry::item(Row::new("copy-json", "JSON"), |_, _| {}),
                MenuEntry::item(Row::new("copy-csv", "CSV"), |_, _| {}),
            ],
        ),
    ]
}

impl Render for OverlayGallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let dismiss: SharedString = "Dismiss".into();
        let open = self.open;
        let inert = open.is_some_and(Open::modal);
        let close = Self::closes(&this);
        // A skipped section keeps its slot so the openers keep their focus handles.
        let page = |show: bool, el: AnyElement| if show { el } else { div().into_any_element() };

        let dialog_cell = |danger: bool| {
            let testid = if danger {
                "gallery-dialog-danger"
            } else {
                "gallery-dialog"
            };
            dialog(testid, "Edit connection", "Close")
                .size(if danger {
                    DialogSize::Lg
                } else {
                    DialogSize::Sm
                })
                .destructive(danger)
                .fixed_height(danger)
                .on_close({
                    let close = close.clone();
                    move |window, cx| close(window, cx)
                })
                .body(div().child(text("Body of the dialog.")))
                .footer(
                    action_button(if danger {
                        "gallery-dialog-danger-confirm"
                    } else {
                        "gallery-dialog-save"
                    })
                    .label("Save")
                    .variant(if danger {
                        ButtonVariant::DialogDanger
                    } else {
                        ButtonVariant::DialogPrimary
                    }),
                )
        };
        let dialogs = div()
            .flex()
            .gap(px(lengths::S_2))
            .child(
                opener("gallery-dialog-open", "Open dialog")
                    .on_press(Self::opens(&this, Open::Dialog)),
            )
            .child(
                opener("gallery-dialog-danger-open", "Open destructive dialog")
                    .on_press(Self::opens(&this, Open::DialogDanger)),
            )
            .when(open == Some(Open::Dialog), |el| {
                el.child(dialog_cell(false))
            })
            .when(open == Some(Open::DialogDanger), |el| {
                el.child(dialog_cell(true))
            })
            .into_any_element();

        let confirm_cell = |at: usize| {
            let close = close.clone();
            let cancel = close.clone();
            let base = confirm(
                "Delete “main”?",
                "This can’t be undone.",
                "Delete",
                "Cancel",
                "Close",
            );
            let base = match at {
                1 => confirm(
                    "Save changes?",
                    "The file changed.",
                    "Save",
                    "Cancel",
                    "Close",
                )
                .tone(Tone::Primary)
                .secondary("Discard"),
                2 => base.pending(true),
                3 => base.error("Couldn’t delete: the branch is checked out."),
                _ => base,
            };
            base.on_confirm(move |window, cx| close(window, cx))
                .on_cancel(move |window, cx| cancel(window, cx))
        };
        let confirms = div()
            .flex()
            .flex_wrap()
            .gap(px(lengths::S_2))
            .children(
                ["Delete", "Save", "Pending", "Error"]
                    .into_iter()
                    .enumerate()
                    .map(|(at, label)| {
                        opener(format!("gallery-confirm-open-{at}"), label)
                            .on_press(Self::opens(&this, Open::Confirm(at)))
                    }),
            )
            .when_some(
                match open {
                    Some(Open::Confirm(at)) => Some(at),
                    _ => None,
                },
                |el, at| el.child(confirm_cell(at)),
            )
            .into_any_element();

        let prompt = div()
            .child(
                opener("gallery-prompt-open", "Rename").on_press(Self::opens(&this, Open::Prompt)),
            )
            .when(open == Some(Open::Prompt), |el| {
                let (submit, cancel) = (close.clone(), close.clone());
                el.child(
                    text_prompt("Rename", &self.prompt, "Cancel", "Save", "Close")
                        .on_submit(move |window, cx| submit(window, cx))
                        .on_close(move |window, cx| cancel(window, cx)),
                )
            })
            .into_any_element();

        let context_items = items(&this, self);
        let menu_items = items(&this, self);
        let long_items = (1..=60)
            .map(|at| {
                MenuEntry::item(
                    Row::new(format!("long-{at}"), format!("Row {at}")),
                    |_, _| {},
                )
            })
            .collect();
        let menu_at = point(px(80.0), px(120.0));
        let menus = div()
            .flex()
            .gap(px(lengths::S_2))
            .child(
                opener("gallery-context-open", "Open context menu")
                    .on_press(Self::opens(&this, Open::Context)),
            )
            .child(
                opener("gallery-menu-open", "Open menu").on_press(Self::opens(&this, Open::Menu)),
            )
            .child(
                opener("gallery-long-menu-open", "Open long menu")
                    .on_press(Self::opens(&this, Open::LongMenu)),
            )
            .when(open == Some(Open::LongMenu), |el| {
                let close = close.clone();
                el.child(
                    context_menu(menu_at, long_items)
                        .testid("gallery-long-menu")
                        .on_close(move |window, cx| close(window, cx)),
                )
            })
            .when(open == Some(Open::Context), |el| {
                let close = close.clone();
                el.child(
                    context_menu(menu_at, context_items)
                        .on_close(move |window, cx| close(window, cx)),
                )
            })
            .when(open == Some(Open::Menu), |el| {
                let close = close.clone();
                el.child(
                    menu("gallery-menu", menu_items).on_close(move |window, cx| close(window, cx)),
                )
            })
            .into_any_element();

        let tips = [
            tooltip_card("Copy name"),
            tooltip_card("Close").shortcut("Esc"),
            tooltip_card("Fetch").details("Downloads new commits without changing files."),
            tooltip_card("Usage").block("Week", || {
                gpui::IntoElement::into_any_element(crate::controls::progress(40.0))
            }),
        ];
        let tooltips = row(tips
            .into_iter()
            .enumerate()
            .map(|(at, card)| {
                let label = card.label();
                opener(format!("gallery-tooltip-{at}"), label)
                    .tooltip(card)
                    .into_any_element()
            })
            .collect());

        let carded_focus = focus_for(&"gallery-focus-carded".into(), window, cx);
        let carded = focus_carded(
            div()
                .id("gallery-focus-carded")
                .track_focus(&carded_focus)
                .child(text("A glyph with a card")),
            tooltip_card("Pull request"),
            &carded_focus,
            gpui::IntoElement::into_any_element,
        )
        .into_any_element();

        let toasts = self
            .toasts
            .iter()
            .map(|data| {
                let id = data.id;
                let remove = |this: &Entity<Self>| {
                    let this = this.clone();
                    move |_: &mut Window, cx: &mut App| {
                        this.update(cx, |gallery, cx| {
                            gallery.toasts.retain(|toast| toast.id != id);
                            cx.notify();
                        });
                    }
                };
                toast(data, dismiss.clone())
                    .on_dismiss(remove(&this))
                    .on_action(remove(&this))
                    .into_any_element()
            })
            .collect();

        let palette_items = vec![
            PaletteItem::new("open", "Open file").matched(0..4),
            PaletteItem::new("settings", "Open settings").matched(0..4),
            PaletteItem::new("quit", "Quit"),
        ];

        let drafts = row(["Nothing typed", "Kept", "Commits", "Asks"]
            .into_iter()
            .enumerate()
            .map(|(at, label)| {
                opener(format!("gallery-draft-open-{at}"), label)
                    .on_press(Self::opens(&this, Open::Draft(at)))
                    .into_any_element()
            })
            .collect());
        let drafted = match open {
            Some(Open::Draft(at)) => {
                let shut = close.clone();
                let draft = match at {
                    0 => Draft::None,
                    1 => Draft::Kept,
                    2 => Draft::Commits,
                    _ => Draft::Asks {
                        dirty: true,
                        on_discard: close.clone(),
                    },
                };
                Some(
                    point_popover("gallery-draft", point(px(80.0), px(120.0)))
                        .draft(draft)
                        .on_close(move |window, cx| shut(window, cx))
                        .child(div().child(text("Escape or a press outside dismisses it."))),
                )
            }
            _ => None,
        };

        let floating = float(
            "gallery-float",
            Order::Popover,
            Place::Under { inset: px(0.0) },
        )
        .press(Press::Through)
        .inline(true)
        .child(
            div()
                .p(px(lengths::S_3))
                .floating_surface()
                .child(text("A surface drawn in place.")),
        )
        .into_any_element();

        let listed = div()
            .relative()
            .w(px(240.0))
            .h(px(lengths::ROW_HEIGHT * 3.0))
            .child(
                list_panel(
                    div()
                        .occlude()
                        .p(px(lengths::S_3))
                        .floating_surface()
                        .child(text("Results under their field.")),
                )
                .inline(),
            )
            .into_any_element();

        let sheet = div()
            .relative()
            .w(px(360.0))
            .h(px(lengths::ROW_HEIGHT * 4.0))
            .child(
                side_sheet(
                    200.0,
                    360.0,
                    div().p(px(lengths::S_3)).child(text("A side sheet.")),
                    |_, _| {},
                )
                .inline(),
            )
            .into_any_element();

        let trigger = window.use_keyed_state("gallery-hover-card-box", cx, |_, _| {
            std::rc::Rc::new(std::cell::Cell::new(gpui::Bounds::default()))
        });
        let trigger = trigger.read(cx).clone();
        let hovering = crate::controls::measured(
            trigger,
            div()
                .id("gallery-hover-card")
                .delayed_card(hover_card(
                    "gallery-hover-card-body",
                    Width::W80,
                    Height::ListSm,
                    |_, _| {
                        div()
                            .children((1..30).map(|at| div().child(text(format!("Line {at}")))))
                            .into_any_element()
                    },
                ))
                .child(text("Hover for a card that stays under the pointer")),
        )
        .into_any_element();
        let pointed = div()
            .child(
                opener("gallery-pointed-open", "Show a tip at a point")
                    .on_press(Self::opens(&this, Open::PointedTip)),
            )
            .when(open == Some(Open::PointedTip), |el| {
                el.child(pointed_tip(
                    tooltip_card("At a point of the window"),
                    point(px(120.0), px(160.0)),
                ))
            })
            .into_any_element();

        let left = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_6))
            .child(section("Dialog", vec![dialogs]))
            .child(section("Confirm", vec![confirms]))
            .child(section("TextPrompt", vec![prompt]))
            .child(section("ContextMenu", vec![menus]))
            .child(page(!inert, section("TooltipCard", vec![tooltips])))
            .child(page(!inert, section("FocusCarded", vec![carded])))
            .child(page(!inert, section("HoverCard", vec![hovering, pointed])))
            .child(page(!inert, section("Float", vec![floating])))
            .child(page(!inert, section("ListPanel", vec![listed])))
            .child(page(!inert, section("SideSheet", vec![sheet])));
        let right = div()
            .flex()
            .flex_col()
            .gap(px(lengths::S_6))
            .child(page(!inert, section("Toast", toasts)))
            .child(page(
                !inert,
                section(
                    "PointPopover",
                    vec![
                        row(vec![
                            point_popover("gallery-popover", point(px(0.0), px(0.0)))
                                .inline(true)
                                .child(div().child(text("A popover opens at a point.")))
                                .into_any_element(),
                            point_popover("gallery-popover-flush", point(px(0.0), px(0.0)))
                                .flush(true)
                                .inline(true)
                                .child(div().p(px(lengths::S_2)).child(text("Flush list popover.")))
                                .child(
                                    toolbar().kind(ToolbarKind::Footer).child(
                                        action_button("gallery-popover-action").label("Close"),
                                    ),
                                )
                                .into_any_element(),
                        ]),
                        drafts,
                    ]
                    .into_iter()
                    .chain(drafted.map(IntoElement::into_any_element))
                    .collect(),
                ),
            ))
            .child(page(
                !inert,
                section(
                    "Palette",
                    vec![
                        palette(&self.query, palette_items, "No commands")
                            .inline(true)
                            .into_any_element(),
                    ],
                ),
            ))
            .child(page(
                !inert,
                section(
                    "Autocomplete",
                    vec![row(vec![
                        autocomplete(
                            vec![
                                Completion::new("created_at")
                                    .detail("timestamp")
                                    .kind("symbol-field"),
                                Completion::new("id").detail("integer").kind("symbol-field"),
                                Completion::new("name"),
                            ],
                            Some(1),
                        )
                        .into_any_element(),
                        autocomplete(Vec::new(), None).into_any_element(),
                    ])],
                ),
            ));

        div()
            .id("gallery-overlay")
            .flex()
            .gap(px(lengths::S_6))
            .items_start()
            .p(px(lengths::S_5))
            .bg(colours::BG.hsla())
            .text_color(colours::FG.hsla())
            .text_scale(TextSize::Md)
            .child(left)
            .child(right)
            .child(window_escape("gallery-escape", {
                let close = Self::closes(&this);
                move |window, cx| close(window, cx)
            }))
    }
}

#[cfg(all(test, feature = "record"))]
mod render_tests {
    use gpui::{TestAppContext, point, px, size};

    use super::OverlayGallery;
    use crate::mark::record;

    fn has(children: &[record::Child], id: &str) -> bool {
        children.iter().any(|child| match child {
            record::Child::Node(node) => node.testid == id || has(&node.children, id),
            record::Child::Text(_) => false,
        })
    }

    /// Draws the page once: a bad mark, a keyed state clash or a missing theme would panic here.
    #[gpui::test]
    fn the_page_draws_every_widget(cx: &mut TestAppContext) {
        cx.update(|app| {
            app.set_reduce_motion(true);
            gpui_component::init(app);
            crate::theme::apply(app);
        });
        let cx = cx.add_empty_window();
        record::reset();
        cx.draw(
            point(px(0.), px(0.)),
            size(px(1600.), px(4000.)),
            |window, cx| record::frame(OverlayGallery::new(window, cx)),
        );
        let roots = record::tree();
        for id in [
            "gallery-dialog-open",
            "gallery-confirm-open-0",
            "gallery-prompt-open",
            "gallery-context-open",
            "gallery-tooltip-2",
            "toast-action",
            "command-palette-item",
            "completion-list",
        ] {
            assert!(has(&roots, id), "{id} is drawn");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::WIDGETS;

    /// Every `#[derive(IntoElement)] pub struct` of `overlay/` is a public widget.
    #[test]
    fn every_public_overlay_widget_has_a_gallery_section() {
        let sources = [
            include_str!("../overlay/autocomplete.rs"),
            include_str!("../overlay/confirm.rs"),
            include_str!("../overlay/dialog.rs"),
            include_str!("../overlay/float.rs"),
            include_str!("../overlay/list_panel.rs"),
            include_str!("../overlay/surface.rs"),
            include_str!("../overlay/menu.rs"),
            include_str!("../overlay/palette.rs"),
            include_str!("../overlay/popover.rs"),
            include_str!("../overlay/prompt.rs"),
            include_str!("../overlay/toast.rs"),
            include_str!("../overlay/tooltip.rs"),
        ];
        let page = include_str!("overlay.rs");
        let mut found = Vec::new();
        for source in sources {
            let mut lines = source.lines();
            while let Some(line) = lines.next() {
                if line.starts_with("#[derive(IntoElement") {
                    let decl = lines.next().unwrap_or_default();
                    if let Some(name) = decl.strip_prefix("pub struct ") {
                        found.push(name.split([' ', '<', '{']).next().unwrap().to_owned());
                    }
                }
            }
        }
        found.sort();
        assert_eq!(found, WIDGETS, "WIDGETS lists every public overlay widget");
        for name in WIDGETS {
            assert!(
                page.contains(&format!("\"{name}\",")),
                "{name} has a gallery section"
            );
        }
    }
}
