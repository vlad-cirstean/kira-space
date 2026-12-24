//! File views shared by git and tasks: the changed-files tree, a file, a diff with threads.

// Declared ahead of their first use: Cargo denies an unused dependency.
use gpui as _;
use gpui_component as _;
use kira_core as _;
use kira_editor as _;
use kira_git_state as _;
use kira_i18n as _;
use kira_markdown as _;
use kira_query as _;
use kira_ui as _;
use kira_wire as _;
use similar as _;
