//! The review list of one branch, built by the slice that owns it and drawn by the window that
//! asked for it.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{AnyView, App, Entity, Global, Subscription, Window};
use kira_wire::gitsession::ReviewFileStatus;
use kira_wire::porcelain::FileChange;

use crate::tabs::store::TabsStore;

pub struct ReviewPaneRef {
    pub window_key: String,
    pub code_repo_id: String,
    pub git_repo_id: String,
    pub root: String,
    pub branch: String,
    /// Empty leaves the base to be resolved.
    pub base: String,
    pub tabs: Entity<TabsStore>,
}

/// Which list a file of the review belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileOrigin {
    Committed,
    Working,
}

type OpenWorking = Rc<dyn Fn(&str, bool, &mut App)>;
type ToggleWorking = Rc<dyn Fn(Vec<String>, bool, &mut App)>;

/// The uncommitted files listed under the committed ones.
#[derive(Clone)]
pub struct WorkingSection {
    pub files: Vec<FileChange>,
    pub reviews: BTreeMap<String, ReviewFileStatus>,
    /// Path, and whether the tab is pinned.
    pub on_open: OpenWorking,
    pub on_toggle: ToggleWorking,
}

pub trait ReviewPane {
    fn view(&self) -> AnyView;
    /// Reads the list and the range again.
    fn refresh(&self, cx: &mut App);
    fn select_file(&self, path: &str, origin: FileOrigin, cx: &mut App);
    /// Moves the list cursor to a file already open elsewhere.
    fn reveal_file(&self, origin: FileOrigin, path: &str, cx: &mut App);
    fn committed_paths(&self, cx: &App) -> Vec<String>;
    fn set_working(&self, section: Option<WorkingSection>, cx: &mut App);
    /// The comments on the reviewed branch that still wait to be sent.
    fn unsent_comments(&self, cx: &App) -> usize;
    fn reload_comments(&self, cx: &mut App);
    /// Runs when the comments change.
    fn on_comments(&self, run: Box<dyn Fn(&mut App)>, cx: &mut App) -> Subscription;
    /// Runs when the list changes.
    fn on_change(&self, run: Box<dyn Fn(&mut App)>, cx: &mut App) -> Subscription;
}

type BuildReviewPane = dyn Fn(ReviewPaneRef, &mut Window, &mut App) -> Rc<dyn ReviewPane>;

pub struct ReviewPaneSlot(pub Rc<BuildReviewPane>);

impl Global for ReviewPaneSlot {}
