//! How the shared tab life reads and writes each protocol's draft.

use kira_studio::api::grpc::GrpcState;
use kira_studio::api::request::{HttpState, same_saved};
use kira_wire::Method;
use kira_wire::bridge::{
    COLLECTIONS_SERVICE_GET_GRPC_REQUEST, COLLECTIONS_SERVICE_GET_REQUEST, CollectionsItemArgs,
};
use kira_wire::model::{SavedGrpcRequest, SavedRequest};
use serde::de::DeserializeOwned;

use super::RequestDoc;

/// One protocol's draft, as the shared tab life reads and writes it.
pub(crate) trait Draft: RequestDoc + Clone + PartialEq {
    type Saved: Clone + PartialEq + DeserializeOwned + Send + Sync + 'static;
    const GET_SAVED: Method<(CollectionsItemArgs,), Self::Saved>;

    fn saved(&self) -> Self::Saved;
    fn same(a: &Self::Saved, b: &Self::Saved) -> bool;
    fn item_id(&self) -> Option<&str>;
    fn name(&self) -> &str;
    fn bind(&mut self, item_id: Option<String>, name: String);
    fn environment(&self) -> &str;
    fn set_environment(&mut self, binding: String);
    fn pane_height(&self) -> i64;
    fn set_pane_height(&mut self, height: i64);
    fn field_descriptions(&self) -> bool;
    fn toggle_descriptions(&mut self);
}

/// The two drafts name these fields alike.
macro_rules! draft {
    ($state:ty, $saved:ty, $get:expr, $same:expr) => {
        impl Draft for $state {
            type Saved = $saved;
            const GET_SAVED: Method<(CollectionsItemArgs,), $saved> = $get;

            fn saved(&self) -> $saved {
                <$state>::saved(self)
            }

            fn same(a: &$saved, b: &$saved) -> bool {
                $same(a, b)
            }
            fn item_id(&self) -> Option<&str> {
                self.item_id.as_deref()
            }

            fn name(&self) -> &str {
                &self.name
            }

            fn bind(&mut self, item_id: Option<String>, name: String) {
                self.item_id = item_id;
                self.name = name;
            }

            fn environment(&self) -> &str {
                &self.environment
            }

            fn set_environment(&mut self, binding: String) {
                self.environment = binding;
            }

            fn pane_height(&self) -> i64 {
                self.request_pane_height
            }

            fn set_pane_height(&mut self, height: i64) {
                self.request_pane_height = height;
            }

            fn field_descriptions(&self) -> bool {
                self.field_descriptions
            }

            fn toggle_descriptions(&mut self) {
                self.field_descriptions = !self.field_descriptions;
            }
        }
    };
}

draft!(
    HttpState,
    SavedRequest,
    COLLECTIONS_SERVICE_GET_REQUEST,
    same_saved
);
draft!(
    GrpcState,
    SavedGrpcRequest,
    COLLECTIONS_SERVICE_GET_GRPC_REQUEST,
    PartialEq::eq
);
