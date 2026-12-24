//! Markdown with Mermaid diagrams, for every screen that shows a document.

// Declared ahead of their first use: Cargo denies an unused dependency.
use anyhow as _;
use gpui as _;
use gpui_component as _;
use kira_core as _;
use kira_i18n as _;
use kira_ui as _;
use merman as _;
use roxmltree as _;
use serde_json as _;
