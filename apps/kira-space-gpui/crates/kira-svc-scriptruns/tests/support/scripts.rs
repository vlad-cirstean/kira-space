use std::sync::{Mutex, PoisonError};

use kira_svc_scriptruns::seams::Scripts;
use kira_svc_scripts::model::StoreError;
use kira_wire::scripts::CustomScript;

#[derive(Default)]
pub(crate) struct MemScripts(pub(crate) Mutex<Vec<CustomScript>>);

impl Scripts for MemScripts {
    fn get(&self, id: &str) -> Result<Option<CustomScript>, StoreError> {
        let scripts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(scripts.iter().find(|script| script.id == id).cloned())
    }

    fn list(&self) -> Result<Vec<CustomScript>, StoreError> {
        let scripts = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(scripts.clone())
    }
}
