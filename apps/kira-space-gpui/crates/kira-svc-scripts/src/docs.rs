//! How one run file is read, and the `AGENTS.md` that says so.

use std::sync::Arc;

use kira_config::{Decode, DocModel, Problem, Schema, SchemaError};
use kira_messages::messages::catalog::backend::CORE_RUNS_STEM_INVALID_BODY;
use kira_svc_agents::provider::Catalog;

use crate::file::{File, stem_of};
use crate::schema;

const INTRO: &str = include_str!("runs_intro.md");

const STEM_RULE: &str = "The file name without .yaml is the run id: lowercase letters, digits, - and _, starting with a letter or digit, up to 80 characters. A file with another name is listed but not used.";

pub type Decoder = Arc<dyn Decode<File>>;

/// The decode of a run file and the model of its docs. `app` is `Space` or `Studio`, and
/// `space_keys` allows `use_ade_dir`.
pub fn decoder(
    models: &Arc<Catalog>,
    space_keys: bool,
    app: &str,
) -> Result<(Decoder, DocModel), SchemaError> {
    // The base schema is compiled in: a failure to assemble it shows as a schema error.
    let bytes = schema::assemble(models, space_keys).unwrap_or_default();
    let schema: Schema<File> = Schema::new(&bytes, schema::rules(models))?;
    let mut model = schema.model().clone();
    model.rules.push(STEM_RULE.to_owned());
    app.clone_into(&mut model.app);
    "Runs".clone_into(&mut model.title);
    INTRO.clone_into(&mut model.intro);
    "<id>.yaml".clone_into(&mut model.pattern);
    "YAML".clone_into(&mut model.format);
    let decode = move |file: &str, text: &[u8]| {
        if stem_of(file).is_none() {
            return Err(Problem {
                message: CORE_RUNS_STEM_INVALID_BODY.text().to_owned(),
                ..Problem::default()
            });
        }
        schema.decode(file, text)
    };
    Ok((Arc::new(decode), model))
}
