//! Gallery page of the `overlay` family: every widget in every state, drawn in place with
//! `inline` where the widget is a window layer. Copy here is placeholder text of the gallery.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, point, px,
};
use gpui_component::input::InputState;

use crate::mark::{mark, text};
use crate::overlay::autocomplete::{Completion, autocomplete};
use crate::overlay::confirm::{Tone, confirm};
use crate::overlay::dialog::{DialogSize, dialog};
use crate::overlay::menu::{MenuEntry, RadioRow, Row, context_menu, menu};
use crate::overlay::palette::{PaletteItem, palette};
use crate::overlay::popover::point_popover;
use crate::overlay::prompt::text_prompt;
use crate::overlay::toast::{ToastData, ToastKind, ToastQueue, toast};
use crate::overlay::tooltip::tooltip_card;
use crate::style::{KiraStyle as _, TextSize};
use crate::tokens::{colours, lengths};
use crate::widgets::button;

/// Every public overlay widget, by its type name. A test fails when one has no section below.
pub const WIDGETS: &[&str] = &[
    "Autocomplete",
    "Confirm",
    "ContextMenu",
    "Dialog",
    "Menu",
    "Palette",
    "PointPopover",
    "TextPrompt",
    "Toast",
    "TooltipCard",
];

pub struct OverlayGallery {
    prompt: Entity<InputState>,
    query: Entity<InputState>,
    context_at: Option<gpui::Point<gpui::Pixels>>,
    toasts: ToastQueue,
}

impl OverlayGallery {
    pub fn new(window: &mut Window, cx: &mut App) -> Entity<Self> {
        let prompt = cx.new(|cx| InputState::new(window, cx).default_value("Release notes"));
        let query = cx.new(|cx| InputState::new(window, cx).placeholder("Type a command"));
        let mut toasts = ToastQueue::default();
        toasts.push(ToastData::new(ToastKind::Ok, "Copied name").ttl_ms(None));
        toasts.push(
            ToastData::new(ToastKind::Error, "Couldn’t save")
                .description("The file is read-only.")
                .action("Retry")
                .ttl_ms(None),
        );
        toasts.push(ToastData::new(ToastKind::Info, "Fetching…").pending());
        toasts.push(ToastData::new(ToastKind::Warn, "Update waiting").ttl_ms(None));
        cx.new(|_| Self {
            prompt,
            query,
            context_at: None,
            toasts,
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

fn items() -> Vec<MenuEntry> {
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
        MenuEntry::checkbox(Row::new("hidden", "Show hidden files"), true, |_, _| {}),
        MenuEntry::checkbox(Row::new("sizes", "Show sizes"), false, |_, _| {}),
        MenuEntry::radio(
            "sort",
            Some("name"),
            vec![
                RadioRow::option(Row::new("sort-name", "Name"), Some("name"), |_, _| {}),
                RadioRow::option(
                    Row::new("sort-colour", "Colour").swatch(colours::ACCENT),
                    Some("colour"),
                    |_, _| {},
                ),
                RadioRow::Separator,
                RadioRow::option(Row::new("sort-none", "None"), None, |_, _| {}),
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let dismiss: SharedString = "Dismiss".into();

        let dialogs = (DialogSize::Sm, DialogSize::Md, DialogSize::Lg);
        let dialog_cell = |size: DialogSize, dirty: bool, destructive: bool, fixed: bool| {
            dialog(
                format!("gallery-dialog-{}-{dirty}-{destructive}", size.name()),
                "Edit connection",
                "Close",
            )
            .size(size)
            .dirty(dirty)
            .destructive(destructive)
            .fixed_height(fixed)
            .inline(true)
            .body(div().child(text("Body of the dialog.")))
            .footer(button("gallery-dialog-save", "Save"))
            .into_any_element()
        };

        let context = {
            let open = self.context_at;
            let this = this.clone();
            let opener = button("gallery-context-open", "Open context menu").on_click({
                let this = this.clone();
                move |_, _, cx| {
                    this.update(cx, |gallery, cx| {
                        gallery.context_at = Some(point(px(80.0), px(120.0)));
                        cx.notify();
                    });
                }
            });
            div()
                .child(opener)
                .when_some(open, |el, at| {
                    el.child(context_menu(at, items()).on_close(move |_, cx| {
                        this.update(cx, |gallery, cx| {
                            gallery.context_at = None;
                            cx.notify();
                        });
                    }))
                })
                .into_any_element()
        };

        let toasts = self
            .toasts
            .visible()
            .iter()
            .map(|data| {
                let id = data.id;
                let this = this.clone();
                toast(data, dismiss.clone())
                    .on_dismiss(move |_, cx| {
                        this.update(cx, |gallery, cx| {
                            gallery.toasts.dismiss(id);
                            cx.notify();
                        });
                    })
                    .into_any_element()
            })
            .collect();

        let palette_items = vec![
            PaletteItem::new("open", "Open file").matched(0..4),
            PaletteItem::new("settings", "Open settings").matched(0..4),
            PaletteItem::new("quit", "Quit"),
        ];

        div()
            .id("gallery-overlay")
            .flex()
            .flex_col()
            .gap(px(lengths::S_6))
            .p(px(lengths::S_5))
            .bg(colours::BG.hsla())
            .text_color(colours::FG.hsla())
            .text_scale(TextSize::Md)
            .child(section(
                "Dialog",
                vec![row(vec![
                    dialog_cell(dialogs.0, false, false, false),
                    dialog_cell(dialogs.1, true, false, false),
                    dialog_cell(dialogs.2, false, true, true),
                ])],
            ))
            .child(section(
                "Confirm",
                vec![row(vec![
                    confirm(
                        "Delete “main”?",
                        "This can’t be undone.",
                        "Delete",
                        "Cancel",
                        "Close",
                    )
                    .inline(true)
                    .into_any_element(),
                    confirm(
                        "Save changes?",
                        "The file changed.",
                        "Save",
                        "Cancel",
                        "Close",
                    )
                    .tone(Tone::Primary)
                    .secondary("Discard")
                    .inline(true)
                    .into_any_element(),
                    confirm(
                        "Delete “main”?",
                        "This can’t be undone.",
                        "Delete",
                        "Cancel",
                        "Close",
                    )
                    .pending(true)
                    .inline(true)
                    .into_any_element(),
                    confirm(
                        "Delete “main”?",
                        "This can’t be undone.",
                        "Delete",
                        "Cancel",
                        "Close",
                    )
                    .error("Couldn’t delete: the branch is checked out.")
                    .inline(true)
                    .into_any_element(),
                ])],
            ))
            .child(section(
                "TextPrompt",
                vec![
                    text_prompt("Rename", &self.prompt, "Cancel", "Save", "Close")
                        .inline(true)
                        .into_any_element(),
                ],
            ))
            .child(section(
                "Menu",
                vec![
                    menu("gallery-menu", items())
                        .autofocus(false)
                        .into_any_element(),
                ],
            ))
            .child(section("ContextMenu", vec![context]))
            .child(section(
                "PointPopover",
                vec![row(vec![
                    point_popover("gallery-popover", point(px(0.0), px(0.0)))
                        .inline(true)
                        .child(div().child(text("A popover opens at a point.")))
                        .into_any_element(),
                    point_popover("gallery-popover-flush", point(px(0.0), px(0.0)))
                        .flush(true)
                        .inline(true)
                        .child(div().p(px(lengths::S_2)).child(text("Flush list popover.")))
                        .into_any_element(),
                ])],
            ))
            .child(section(
                "TooltipCard",
                vec![row(vec![
                    tooltip_card("Copy name").into_any_element(),
                    tooltip_card("Close").shortcut("Esc").into_any_element(),
                    tooltip_card("Fetch")
                        .details("Downloads new commits without changing files.")
                        .into_any_element(),
                ])],
            ))
            .child(section("Toast", toasts))
            .child(section(
                "Palette",
                vec![
                    palette(&self.query, palette_items, "No commands")
                        .inline(true)
                        .into_any_element(),
                ],
            ))
            .child(section(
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
            ))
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
            "confirm-dialog",
            "confirm-dialog-confirm",
            "text-prompt-input",
            "gallery-menu",
            "menu-item-open",
            "menu-radio-sort",
            "menu-item-locked-reason",
            "tooltip-details",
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
