//! Settings > Data: how many rows a page of data holds.

use gpui::{Context, Entity, IntoElement, ParentElement as _, Render, Subscription, Window};
use kira_core::settings::{SettingsStore, default_settings};
use kira_core::slices::SettingsDraft;
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;
use kira_ui::forms::{ToggleItem, ToggleSize, ToggleVariant, toggle_group};
use kira_ui::row;
use kira_ui::scale::Space;
use kira_wire::model::DataSettings;

use super::draft::merged;
use super::rows::{edit, headed, resetter};

const PAGE_SIZES: [i64; 4] = [10, 100, 1000, 10_000];

fn defaults() -> DataSettings {
    default_settings().data
}

pub(crate) struct DataPane {
    draft: Entity<SettingsDraft>,
    _subscription: Subscription,
}

impl DataPane {
    pub(crate) fn new(draft: Entity<SettingsDraft>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&draft, |_, _, cx| cx.notify());
        Self {
            draft,
            _subscription: subscription,
        }
    }
}

impl Render for DataPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = merged(&SettingsStore::get(cx), &self.draft.read(cx).patch)
            .data
            .default_page_size;
        let reset = resetter(cx, defaults, |this: &mut Self, d, cx| {
            edit(&this.draft, cx, |p| {
                p.data.get_or_insert_default().default_page_size = Some(d.default_page_size);
            });
        });
        let draft = self.draft.clone();
        let items = PAGE_SIZES.map(|size| ToggleItem {
            value: size.to_string().into(),
            label: size.to_string().into(),
            icon: None,
        });
        let choice = toggle_group(
            "settings-default-page-size",
            items.into(),
            vec![current.to_string().into()],
        )
        .variant(ToggleVariant::Outline)
        .size(ToggleSize::KiraLg)
        .on_change(move |chosen, _, cx| {
            // Pressing the pressed one keeps it.
            if let Some(size) = chosen.first().and_then(|c| c.parse().ok()) {
                edit(&draft, cx, |p| {
                    p.data.get_or_insert_default().default_page_size = Some(size);
                });
            }
        });
        headed(
            t(cx, studio::SETTINGS_DATA_PAGE_SIZE_LABEL, &[]),
            "settings-reset-data-defaultPageSize",
            current == defaults().default_page_size,
            cx,
            reset,
            row(Space::S0).child(choice),
        )
    }
}
