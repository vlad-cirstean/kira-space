//! An HTTP request tab's state, the same JSON the web app stores, and what it saves and sends.

use std::collections::BTreeMap;

use kira_wire::httpclient;
use kira_wire::model::{SavedField, SavedFile, SavedFormField, SavedHeader, SavedRequest};
use serde::{Deserialize, Serialize};

use super::headers::explicit_content_type;

/// The stored spelling of a method the builder offers, else `GET`.
pub fn builder_method(method: &str) -> &'static str {
    crate::api::HTTP_METHODS
        .into_iter()
        .find(|m| m.eq_ignore_ascii_case(method))
        .unwrap_or("GET")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BodyMode {
    #[default]
    None,
    Raw,
    Code,
    Urlencoded,
    Formdata,
    File,
}

impl BodyMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Raw => "raw",
            Self::Code => "code",
            Self::Urlencoded => "urlencoded",
            Self::Formdata => "formdata",
            Self::File => "file",
        }
    }

    pub fn parse(name: &str) -> Self {
        [
            Self::Raw,
            Self::Code,
            Self::Urlencoded,
            Self::Formdata,
            Self::File,
        ]
        .into_iter()
        .find(|m| m.name() == name)
        .unwrap_or_default()
    }
}

pub const CODE_LANGUAGES: [&str; 4] = ["javascript", "json", "html", "xml"];

pub fn code_content_type(language: &str) -> &'static str {
    match language {
        "javascript" => "application/javascript",
        "html" => "text/html",
        "xml" => "application/xml",
        _ => "application/json",
    }
}

/// The `Content-Type` the backend adds per mode; empty where it sends none.
pub fn default_content_type(mode: BodyMode, language: &str) -> &'static str {
    match mode {
        BodyMode::None | BodyMode::File => "",
        BodyMode::Raw => "text/plain",
        BodyMode::Code => code_content_type(language),
        BodyMode::Urlencoded => "application/x-www-form-urlencoded",
        BodyMode::Formdata => "multipart/form-data; boundary=…",
    }
}

fn enabled() -> bool {
    true
}

/// A header or urlencoded row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default = "enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub description: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    #[default]
    Text,
    File,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FormRow {
    pub name: String,
    pub kind: FieldKind,
    pub value: String,
    pub path: String,
    pub file_name: String,
    pub file_size: i64,
    pub content_type: String,
    pub enabled: bool,
    pub description: String,
}

impl Default for FormRow {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: FieldKind::Text,
            value: String::new(),
            path: String::new(),
            file_name: String::new(),
            file_size: 0,
            content_type: String::new(),
            enabled: true,
            description: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BinaryFile {
    pub path: String,
    pub name: String,
    pub size: i64,
}

/// Per-request overrides; `None` inherits the api settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub http_version: Option<String>,
    pub request_timeout_ms: Option<i64>,
    pub max_response_mb: Option<i64>,
    pub ssl_verify: Option<bool>,
    pub follow_redirects: Option<bool>,
    pub max_redirects: Option<i64>,
    pub disable_cookie_jar: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestPane {
    #[default]
    Params,
    Headers,
    Body,
    Settings,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResponsePane {
    #[default]
    Body,
    Headers,
    History,
    Raw,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResponseView {
    #[default]
    Pretty,
    Raw,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HttpState {
    pub method: String,
    pub url: String,
    pub headers: Vec<Row>,
    pub body_mode: BodyMode,
    pub body: String,
    pub code: String,
    pub code_language: String,
    pub url_encoded: Vec<Row>,
    pub form_data: Vec<FormRow>,
    pub binary_file: Option<BinaryFile>,
    pub param_descriptions: BTreeMap<String, String>,
    pub field_descriptions: bool,
    pub item_id: Option<String>,
    pub name: String,
    pub environment: String,
    pub settings: Settings,
    pub request_pane: RequestPane,
    pub response_pane: ResponsePane,
    pub response_view: ResponseView,
    pub request_pane_height: i64,
}

impl Default for HttpState {
    fn default() -> Self {
        Self {
            method: "GET".to_owned(),
            url: String::new(),
            headers: Vec::new(),
            body_mode: BodyMode::None,
            body: String::new(),
            code: String::new(),
            code_language: "json".to_owned(),
            url_encoded: Vec::new(),
            form_data: Vec::new(),
            binary_file: None,
            param_descriptions: BTreeMap::new(),
            field_descriptions: false,
            item_id: None,
            name: String::new(),
            environment: crate::environments::BINDING_OFF.to_owned(),
            settings: Settings::default(),
            request_pane: RequestPane::Params,
            response_pane: ResponsePane::Body,
            response_view: ResponseView::Pretty,
            request_pane_height: 0,
        }
    }
}

fn named(rows: &[Row]) -> impl Iterator<Item = &Row> {
    rows.iter()
        .filter(|r| r.enabled && !r.name.trim().is_empty())
}

impl HttpState {
    /// Fills a method the builder does not offer and stored tabs from before one existed.
    pub fn settle(mut self) -> Self {
        builder_method(&self.method).clone_into(&mut self.method);
        self
    }

    pub fn has_body(&self) -> bool {
        match self.body_mode {
            BodyMode::None => false,
            BodyMode::Raw => !self.body.trim().is_empty(),
            BodyMode::Code => !self.code.trim().is_empty(),
            BodyMode::Urlencoded => named(&self.url_encoded).next().is_some(),
            BodyMode::Formdata => self
                .form_data
                .iter()
                .any(|f| f.enabled && !f.name.trim().is_empty()),
            BodyMode::File => self.binary_file.is_some(),
        }
    }

    /// The `Content-Type` an enabled header row sets.
    pub fn user_content_type(&self) -> Option<String> {
        let on: Vec<SavedHeader> = self
            .headers
            .iter()
            .filter(|h| h.enabled)
            .map(|h| SavedHeader {
                name: h.name.clone(),
                value: h.value.clone(),
                ..SavedHeader::default()
            })
            .collect();
        explicit_content_type(&on).map(str::to_owned)
    }

    pub fn wire_headers(&self) -> Vec<httpclient::Header> {
        named(&self.headers)
            .map(|h| httpclient::Header {
                name: h.name.clone(),
                value: h.value.clone(),
            })
            .collect()
    }

    /// Only the active mode's fields cross.
    pub fn wire_body(&self) -> httpclient::Body {
        let mode = self.body_mode;
        let only = |want: BodyMode, text: &str| {
            if mode == want {
                text.to_owned()
            } else {
                String::new()
            }
        };
        httpclient::Body {
            mode: mode.name().to_owned(),
            raw: only(BodyMode::Raw, &self.body),
            code: only(BodyMode::Code, &self.code),
            code_language: only(BodyMode::Code, &self.code_language),
            url_encoded: named(&self.url_encoded)
                .filter(|_| mode == BodyMode::Urlencoded)
                .map(|f| httpclient::Field {
                    name: f.name.clone(),
                    value: f.value.clone(),
                })
                .collect(),
            form_data: self
                .form_data
                .iter()
                .filter(|f| mode == BodyMode::Formdata && f.enabled && !f.name.trim().is_empty())
                .map(|f| httpclient::FormField {
                    name: f.name.clone(),
                    kind: match f.kind {
                        FieldKind::Text => "text".to_owned(),
                        FieldKind::File => "file".to_owned(),
                    },
                    value: f.value.clone(),
                    path: f.path.clone(),
                    content_type: f.content_type.clone(),
                })
                .collect(),
            file: self
                .binary_file
                .as_ref()
                .filter(|_| mode == BodyMode::File)
                .map(|f| f.path.clone())
                .unwrap_or_default(),
        }
    }

    pub fn wire_options(&self) -> httpclient::Options {
        let s = &self.settings;
        httpclient::Options {
            http_version: s.http_version.clone(),
            request_timeout_ms: s.request_timeout_ms,
            max_response_mb: s.max_response_mb,
            ssl_verify: s.ssl_verify,
            follow_redirects: s.follow_redirects,
            max_redirects: s.max_redirects,
            disable_cookie_jar: s.disable_cookie_jar,
            ephemeral: false,
        }
    }

    pub fn saved(&self) -> SavedRequest {
        let fields = |rows: &[Row]| {
            rows.iter()
                .map(|r| SavedField {
                    name: r.name.clone(),
                    value: r.value.clone(),
                    enabled: r.enabled,
                    description: r.description.clone(),
                })
                .collect()
        };
        SavedRequest {
            method: self.method.clone(),
            url: self.url.clone(),
            headers: self
                .headers
                .iter()
                .map(|r| SavedHeader {
                    name: r.name.clone(),
                    value: r.value.clone(),
                    enabled: r.enabled,
                    description: r.description.clone(),
                })
                .collect(),
            body_mode: self.body_mode.name().to_owned(),
            body: self.body.clone(),
            code: self.code.clone(),
            code_language: self.code_language.clone(),
            url_encoded: fields(&self.url_encoded),
            form_data: self
                .form_data
                .iter()
                .map(|f| SavedFormField {
                    name: f.name.clone(),
                    kind: match f.kind {
                        FieldKind::Text => "text".to_owned(),
                        FieldKind::File => "file".to_owned(),
                    },
                    value: f.value.clone(),
                    path: f.path.clone(),
                    file_name: f.file_name.clone(),
                    file_size: f.file_size,
                    content_type: f.content_type.clone(),
                    enabled: f.enabled,
                    description: f.description.clone(),
                })
                .collect(),
            binary_file: self.binary_file.as_ref().map(|f| SavedFile {
                path: f.path.clone(),
                name: f.name.clone(),
                size: f.size,
            }),
            param_descriptions: self.param_descriptions.clone(),
        }
    }

    /// Takes a saved or parsed request's fields, leaving the tab's own.
    pub fn load(&mut self, saved: &SavedRequest) {
        let fields = |rows: &[SavedField]| {
            rows.iter()
                .map(|r| Row {
                    name: r.name.clone(),
                    value: r.value.clone(),
                    enabled: r.enabled,
                    description: r.description.clone(),
                })
                .collect()
        };
        builder_method(&saved.method).clone_into(&mut self.method);
        self.url.clone_from(&saved.url);
        self.headers = saved
            .headers
            .iter()
            .map(|r| Row {
                name: r.name.clone(),
                value: r.value.clone(),
                enabled: r.enabled,
                description: r.description.clone(),
            })
            .collect();
        self.body_mode = BodyMode::parse(&saved.body_mode);
        self.body.clone_from(&saved.body);
        self.code.clone_from(&saved.code);
        if !saved.code_language.is_empty() {
            self.code_language.clone_from(&saved.code_language);
        }
        self.url_encoded = fields(&saved.url_encoded);
        self.form_data = saved
            .form_data
            .iter()
            .map(|f| FormRow {
                name: f.name.clone(),
                kind: if f.kind == "file" {
                    FieldKind::File
                } else {
                    FieldKind::Text
                },
                value: f.value.clone(),
                path: f.path.clone(),
                file_name: f.file_name.clone(),
                file_size: f.file_size,
                content_type: f.content_type.clone(),
                enabled: f.enabled,
                description: f.description.clone(),
            })
            .collect();
        self.binary_file = saved.binary_file.as_ref().map(|f| BinaryFile {
            path: f.path.clone(),
            name: f.name.clone(),
            size: f.size,
        });
        self.param_descriptions
            .clone_from(&saved.param_descriptions);
    }
}

/// Whether two documents differ where the user can edit them. A file's name and size follow its
/// path.
pub fn same_saved(a: &SavedRequest, b: &SavedRequest) -> bool {
    let settle = |s: &SavedRequest| {
        let mut s = s.clone();
        builder_method(&s.method).clone_into(&mut s.method);
        for field in &mut s.form_data {
            field.file_name.clear();
            field.file_size = 0;
        }
        if let Some(file) = &mut s.binary_file {
            file.name.clear();
            file.size = 0;
        }
        s
    };
    settle(a) == settle(b)
}
