//! A gRPC request tab's state, the same JSON the web app stores, and what it saves.

use kira_wire::grpcclient::MetaPair;
use kira_wire::model::{SavedGrpcMetaRow, SavedGrpcRequest};
use serde::{Deserialize, Serialize};

use super::request::Row;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TlsMode {
    Plaintext,
    #[default]
    Tls,
}

impl TlsMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Plaintext => "plaintext",
            Self::Tls => "tls",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DescriptorMode {
    #[default]
    Reflection,
    Proto,
}

impl DescriptorMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Reflection => "reflection",
            Self::Proto => "proto",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestPane {
    #[default]
    Message,
    Metadata,
    Schema,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResponsePane {
    #[default]
    Messages,
    Metadata,
    History,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GrpcState {
    pub target: String,
    pub tls_mode: TlsMode,
    pub ca_file: String,
    pub server_name: String,
    pub descriptor_mode: DescriptorMode,
    pub proto_path: String,
    pub import_paths: Vec<String>,
    pub service: String,
    pub method: String,
    pub message: String,
    pub metadata: Vec<Row>,
    pub item_id: Option<String>,
    pub name: String,
    pub environment: String,
    pub request_pane: RequestPane,
    pub response_pane: ResponsePane,
    pub request_pane_height: i64,
    pub field_descriptions: bool,
}

impl Default for GrpcState {
    fn default() -> Self {
        Self {
            target: String::new(),
            tls_mode: TlsMode::Tls,
            ca_file: String::new(),
            server_name: String::new(),
            descriptor_mode: DescriptorMode::Reflection,
            proto_path: String::new(),
            import_paths: Vec::new(),
            service: String::new(),
            method: String::new(),
            message: String::new(),
            metadata: Vec::new(),
            item_id: None,
            name: String::new(),
            environment: crate::environments::BINDING_OFF.to_owned(),
            request_pane: RequestPane::Message,
            response_pane: ResponsePane::Messages,
            request_pane_height: 0,
            field_descriptions: false,
        }
    }
}

impl GrpcState {
    /// Only enabled, named rows cross the wire.
    pub fn wire_metadata(&self) -> Vec<MetaPair> {
        self.metadata
            .iter()
            .filter(|r| r.enabled && !r.name.trim().is_empty())
            .map(|r| MetaPair {
                name: r.name.clone(),
                value: r.value.clone(),
            })
            .collect()
    }

    pub fn saved(&self) -> SavedGrpcRequest {
        SavedGrpcRequest {
            target: self.target.clone(),
            tls_mode: self.tls_mode.name().to_owned(),
            ca_file: self.ca_file.clone(),
            server_name: self.server_name.clone(),
            descriptor_mode: self.descriptor_mode.name().to_owned(),
            proto_path: self.proto_path.clone(),
            import_paths: self.import_paths.clone(),
            service: self.service.clone(),
            method: self.method.clone(),
            message: self.message.clone(),
            metadata: self
                .metadata
                .iter()
                .map(|r| SavedGrpcMetaRow {
                    name: r.name.clone(),
                    value: r.value.clone(),
                    enabled: r.enabled,
                    description: r.description.clone(),
                })
                .collect(),
        }
    }
}

const CODE_NAMES: [&str; 17] = [
    "OK",
    "Canceled",
    "Unknown",
    "InvalidArgument",
    "DeadlineExceeded",
    "NotFound",
    "AlreadyExists",
    "PermissionDenied",
    "ResourceExhausted",
    "FailedPrecondition",
    "Aborted",
    "OutOfRange",
    "Unimplemented",
    "Internal",
    "Unavailable",
    "DataLoss",
    "Unauthenticated",
];

pub fn code_name(code: i64) -> &'static str {
    usize::try_from(code)
        .ok()
        .and_then(|c| CODE_NAMES.get(c))
        .copied()
        .unwrap_or("UNKNOWN")
}

/// Metadata keys a person types, by group: no pseudo-headers and no client-set or trailer-only keys.
pub const REQUEST_METADATA: [(&str, &str); 3] = [
    ("auth", "authorization x-api-key cookie"),
    (
        "call",
        "grpc-timeout grpc-encoding grpc-accept-encoding grpc-message-type",
    ),
    ("tracing", "x-request-id traceparent tracestate user-agent"),
];

pub fn metadata_value_completions(name: &str) -> &'static [&'static str] {
    match name.trim().to_ascii_lowercase().as_str() {
        "authorization" => &["Bearer ", "Basic ", "Digest ", "Token ", "ApiKey "],
        "grpc-accept-encoding" => &["identity", "gzip"],
        _ => &[],
    }
}
