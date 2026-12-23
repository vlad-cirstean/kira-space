//! The command palette's model: the commands, ranking by the typed query, recent picks first on an
//! empty one, and when a chosen command runs.
//!
//! No host draws it yet: `kira_ui::overlay::palette` takes a `gpui_component` input state that
//! this crate cannot name.

use std::rc::Rc;

use gpui::{App, Context, SharedString};
use kira_ui::overlay::PaletteItem;
use kira_ui::picker::{PickerOption, rank_options};

use crate::prompts::picker_recents::PickerRecents;

/// The recents key the web's palette uses.
const RECENTS_KEY: &str = "palette";

#[derive(Clone)]
pub struct PaletteCommand {
    pub id: SharedString,
    pub label: SharedString,
    pub run: Rc<dyn Fn(&mut App)>,
    /// Moves focus itself: runs after the palette closed and gave focus back, so the restore
    /// cannot undo it.
    pub moves_focus: bool,
}

pub struct Palette {
    commands: Vec<PaletteCommand>,
    open: bool,
    recents: PickerRecents,
    /// A focus-moving command waits for the close to finish.
    waiting: Option<PaletteCommand>,
}

impl Palette {
    pub fn new(cx: &App) -> Self {
        Self {
            commands: Vec::new(),
            open: false,
            recents: PickerRecents::load(cx),
            waiting: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set_commands(&mut self, commands: Vec<PaletteCommand>, cx: &mut Context<Self>) {
        self.commands = commands;
        cx.notify();
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.open = true;
        cx.notify();
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.open = !self.open;
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        cx.notify();
    }

    /// Runs the focus-moving command chosen before. The host calls it once the palette's layer
    /// closed and gave focus back.
    pub fn run_waiting(&mut self, cx: &mut Context<Self>) {
        if let Some(command) = self.waiting.take() {
            cx.defer(move |cx| (command.run)(cx));
        }
    }

    /// The rows for `query`: label hits best first; with no query the recent commands lead.
    pub fn items(&self, query: &str) -> Vec<PaletteItem> {
        let options: Vec<PickerOption> = self
            .commands
            .iter()
            .map(|c| PickerOption::new(c.id.clone(), c.label.clone()))
            .collect();
        let recent: Vec<SharedString> = self
            .recents
            .recent(RECENTS_KEY)
            .iter()
            .map(|id| id.clone().into())
            .collect();
        rank_options(&options, &[], query, &recent)
            .ordered
            .iter()
            .map(|ranked| {
                let command = &self.commands[ranked.index];
                let mut item = PaletteItem::new(command.id.clone(), command.label.clone());
                for range in &ranked.ranges {
                    item = item.matched(range.clone());
                }
                item
            })
            .collect()
    }

    /// Chooses a command: remembers it, closes, and runs it now or once the close finished.
    pub fn choose(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(command) = self.commands.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        self.recents.note(RECENTS_KEY, id, cx);
        if command.moves_focus {
            self.waiting = Some(command);
            self.close(cx);
        } else {
            self.close(cx);
            cx.defer(move |cx| (command.run)(cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use gpui::{AppContext as _, TestAppContext};

    use super::*;
    use crate::persisted::{MemoryStorage, Persisted};

    fn command(
        id: &str,
        label: &str,
        moves_focus: bool,
        ran: &Rc<RefCell<Vec<String>>>,
    ) -> PaletteCommand {
        let (id, ran) = (id.to_owned(), ran.clone());
        PaletteCommand {
            id: id.clone().into(),
            label: label.to_owned().into(),
            run: Rc::new(move |_| ran.borrow_mut().push(id.clone())),
            moves_focus,
        }
    }

    #[gpui::test]
    fn recent_commands_lead_an_empty_query_and_a_focus_mover_runs_after_the_close(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| cx.set_global(Persisted(Rc::new(MemoryStorage::new(BTreeMap::new())))));
        let ran = Rc::new(RefCell::new(Vec::new()));
        let palette = cx.new(|cx| Palette::new(cx));
        palette.update(cx, |p, cx| {
            p.set_commands(
                vec![
                    command("a", "Alpha", false, &ran),
                    command("b", "Beta", true, &ran),
                    command("c", "Gamma", false, &ran),
                ],
                cx,
            );
            p.open(cx);
            p.choose("c", cx);
        });
        cx.run_until_parked();
        assert_eq!(*ran.borrow(), ["c"]);
        let ids = |q: &str, cx: &TestAppContext| -> Vec<String> {
            palette.read_with(cx, |p, _| {
                p.items(q).iter().map(|i| i.id.to_string()).collect()
            })
        };
        assert_eq!(ids("", cx)[0], "c", "the last pick leads");
        assert_eq!(ids("bet", cx), ["b"]);

        palette.update(cx, |p, cx| {
            p.open(cx);
            p.choose("b", cx);
            assert!(!p.is_open());
        });
        assert_eq!(*ran.borrow(), ["c"], "waits for the close to finish");
        palette.update(cx, |p, cx| p.run_waiting(cx));
        cx.run_until_parked();
        assert_eq!(*ran.borrow(), ["c", "b"]);
    }
}
