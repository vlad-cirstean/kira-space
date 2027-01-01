//! The settings section of the folder's `AGENTS.md`.

use kira_config::{DocModel, Schema};

use crate::error::SettingsError;
use crate::model::Settings;
use crate::store::{FILE, MAX_BYTES, Store};

const AGENTS_INTRO: &str = include_str!("agents_intro.md");
const SETTINGS_INTRO: &str = include_str!("settings_intro.md");

pub(crate) fn section(schema: &Schema<Settings>, app: &str) -> DocModel {
    let mut model = schema.model().clone();
    FILE.clone_into(&mut model.pattern);
    "YAML".clone_into(&mut model.format);
    model.singleton = true;
    model.max_bytes = MAX_BYTES;
    SETTINGS_INTRO.clone_into(&mut model.intro);
    app.clone_into(&mut model.app);
    model
}

impl Store {
    /// Writes the folder's `AGENTS.md`: the folder's intro, the context file's section and this
    /// file's.
    pub fn write_docs(&self, context: DocModel) -> Result<(), SettingsError> {
        let model = DocModel {
            app: self.doc_model.app.clone(),
            title: context.title.clone(),
            intro: AGENTS_INTRO.to_owned(),
            sections: vec![context, self.doc_model.clone()],
            ..DocModel::default()
        };
        self.folder
            .write_docs(&model)
            .map_err(SettingsError::failed)
    }
}
