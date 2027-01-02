use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, PoisonError};

use kira_base::mask::Masker;
use kira_svc_scriptruns::seams::{MaskError, Masks};
use kira_svc_scripts::model::StoreError;
use kira_wire::Secret;

#[derive(Default)]
pub(crate) struct MemMasks {
    pub(crate) sealed: Mutex<BTreeMap<String, Vec<Secret>>>,
    /// Runs whose mask does not open.
    pub(crate) unreadable: Mutex<BTreeSet<String>>,
}

impl Masks for MemMasks {
    fn seal(&self, run_id: &str, values: &[Secret]) -> Result<(), StoreError> {
        let mut sealed = self.sealed.lock().unwrap_or_else(PoisonError::into_inner);
        sealed.insert(run_id.to_owned(), values.to_vec());
        Ok(())
    }

    fn open(&self, run_id: &str) -> Result<Masker, MaskError> {
        let unreadable = self
            .unreadable
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if unreadable.contains(run_id) {
            return Err(MaskError::Unreadable);
        }
        let sealed = self.sealed.lock().unwrap_or_else(PoisonError::into_inner);
        let values = sealed.get(run_id).into_iter().flatten();
        Ok(Masker::new(values.map(|value| value.0.as_str())))
    }

    fn drop_mask(&self, run_id: &str) -> Result<(), StoreError> {
        let mut sealed = self.sealed.lock().unwrap_or_else(PoisonError::into_inner);
        sealed.remove(run_id);
        Ok(())
    }

    fn owners(&self) -> Result<Vec<String>, StoreError> {
        let sealed = self.sealed.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(sealed.keys().cloned().collect())
    }
}
