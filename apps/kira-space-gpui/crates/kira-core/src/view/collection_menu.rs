//! The "Move to collection" submenu the script and request trees share.

use std::rc::Rc;

use gpui::{App, SharedString};
use kira_i18n::messages::catalog::{common, workbench};

use crate::dialogs::context_menu::{Entry, MenuItem, RadioOption, RadioRow};
use crate::text::t;

type Move = Rc<dyn Fn(Option<String>, &mut App)>;
type CanMove = Rc<dyn Fn(Option<&str>) -> bool>;
type New = Rc<dyn Fn(&mut App)>;

pub struct MoveToCollection {
    /// Every collection, as id and name.
    pub collections: Vec<(String, String)>,
    /// The collection every picked row is in; `None` when they differ or are in none.
    pub current: Option<String>,
    /// Offers "no collection" too.
    pub allow_none: bool,
    /// Whether moving there would change anything.
    pub can_move: CanMove,
    pub on_move: Move,
    /// The "new collection" row, where the tree offers one.
    pub on_new: Option<New>,
}

pub fn move_to_collection(spec: MoveToCollection, cx: &App) -> MenuItem {
    let none = spec.allow_none.then(|| {
        let label = t(cx, common::COLLECTION_NONE_OPTION, &[]);
        (None, "move-to-none".to_owned(), label)
    });
    let listed = spec
        .collections
        .into_iter()
        .map(|(id, name)| (Some(id.clone()), format!("move-to-{id}"), name));
    let options = none
        .into_iter()
        .chain(listed)
        .map(|(value, id, label)| {
            let mut entry = Entry::new(id, label, "folder-library");
            entry.icon = None;
            entry.disabled = !(spec.can_move)(value.as_deref());
            let (on_move, to) = (spec.on_move.clone(), value.clone());
            RadioRow::Option(Box::new(RadioOption {
                entry,
                value: value.map(SharedString::from),
                rerun: true,
                run: Rc::new(move |cx: &mut App| on_move(to.clone(), cx)),
            }))
        })
        .collect();
    let mut items = vec![
        MenuItem::Radio {
            id: "move-to".into(),
            value: spec.current.map(Into::into),
            items: options,
        },
        MenuItem::Separator,
    ];
    if let Some(on_new) = spec.on_new {
        let new = Entry::new(
            "move-to-new",
            t(cx, common::NEW_COLLECTION_LABEL, &[]),
            "new-folder",
        );
        items.push(MenuItem::item(new, move |cx| on_new(cx)));
    }
    MenuItem::Submenu {
        entry: Entry::new(
            "move-to-collection",
            t(cx, workbench::COLLECTION_MENU_MOVE_LABEL, &[]),
            "folder-library",
        ),
        items,
    }
}
