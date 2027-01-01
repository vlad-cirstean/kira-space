//! The dialog's edits applied to its draft text.

use kira_config::{ConfigError, MAX_FILE_BYTES};
use kira_wire::configfs::FormResult;
use kira_wire::scripts::FormArgs;

use crate::loader::Loader;
use crate::model::ScriptsError;

fn too_large() -> ScriptsError {
    ScriptsError::BadRequest(ConfigError::TooLarge.to_string())
}

impl Loader {
    /// `args.text` after the edits, with its value. Nothing is saved.
    pub fn form(&self, args: &FormArgs) -> Result<FormResult, ScriptsError> {
        if args.file.is_empty() {
            return Err(ScriptsError::Required("file"));
        }
        if args.text.len() > MAX_FILE_BYTES {
            return Err(too_large());
        }
        let out = kira_config::form(self.decode.as_ref(), &args.file, &args.text, &args.edits);
        if out.text.len() > MAX_FILE_BYTES {
            return Err(too_large());
        }
        Ok(out)
    }
}
