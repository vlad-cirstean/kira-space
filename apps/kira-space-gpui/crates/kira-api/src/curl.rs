//! A pasted curl command read into the fields a request tab holds. Nothing is executed.

mod flags;
#[cfg(test)]
mod tests;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use kira_core::text::base_name as path_base_name;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::workbench as text;
use kira_studio::api::HTTP_METHODS;
use kira_studio::api::headers::explicit_content_type;
use kira_studio::api::template;
use kira_studio::shell_words::{self, Unterminated};
use kira_wire::httpclient;
use kira_wire::model::{SavedField, SavedFile, SavedFormField, SavedHeader, SavedRequest};

use flags::{Flag, Known};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum WarningKind {
    ShellOperator,
    UnknownFlag,
    UnsupportedFlag,
    MethodCoerced,
    MultipleUrls,
    HeaderMalformed,
    DataFileInline,
    UnresolvedFile,
    FormFileContent,
    FormFilename,
    ImpliedContentType,
    CredentialInCommand,
    NoUrl,
    ContentLengthDropped,
    ChunkedTransferEncoding,
}

/// What the import could not carry over, worded from the catalog. Params may quote the command,
/// credentials included, so never log one.
#[derive(Clone)]
pub struct CurlWarning {
    pub kind: WarningKind,
    pub message: Message,
    pub params: Vec<(&'static str, Arg)>,
}

#[derive(Clone)]
pub struct ParsedCurl {
    /// Only what a curl command can express; the caller patches a fresh tab with it.
    pub request: SavedRequest,
    pub warnings: Vec<CurlWarning>,
}

fn base_name(command: &str) -> String {
    command
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn is_curl(command: &str) -> bool {
    matches!(base_name(command).as_str(), "curl" | "curl.exe")
}

/// The first word, quoted or bare, and what follows it.
fn command_word(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    for quote in ['"', '\''] {
        if let Some((word, rest)) = line.strip_prefix(quote).and_then(|r| r.split_once(quote)) {
            return Some((word, rest));
        }
    }
    if line.is_empty() {
        return None;
    }
    let end = line.find(char::is_whitespace).unwrap_or(line.len());
    Some(line.split_at(end))
}

/// Whether pasted `text` is a curl command to import rather than a URL to paste.
pub fn looks_like_curl(text: &str) -> bool {
    let Some(line) = text
        .split('\n')
        .map(str::trim)
        .find(|line| !line.is_empty())
    else {
        return false;
    };
    // A shell or README prompt in front of the command.
    let line = ["$ ", "# ", "> ", "❯ ", "% "]
        .iter()
        .find_map(|prompt| line.strip_prefix(prompt))
        .map_or(line, str::trim_start);
    command_word(line).is_some_and(|(word, rest)| {
        rest.starts_with(char::is_whitespace) && !rest.trim().is_empty() && is_curl(word)
    })
}

/// The arguments after `curl`, cut at the first bare shell operator.
fn tokenize(text: &str) -> Result<(Vec<String>, Vec<CurlWarning>), &'static str> {
    // A `\` before `\r` would escape it, leaking "\r" arguments from CRLF continuations.
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    // The command word goes before the split, which would eat a Windows path's backslashes.
    let text = match command_word(&text) {
        Some((word, rest)) if is_curl(word) => rest,
        _ => &text,
    };
    let mut argv = shell_words::split(text).map_err(|open| match open {
        Unterminated::Quote => "Got EOF while in a quoted string",
        Unterminated::Escape => "Got EOF while in an escape sequence",
    })?;
    let mut warnings = Vec::new();
    if let Some(operator) = shell_words::cut_at_operator(&mut argv) {
        warnings.push(CurlWarning {
            kind: WarningKind::ShellOperator,
            message: text::API_IMPORT_SHELL_OPERATOR_BODY,
            params: vec![("token", operator.as_str().into())],
        });
    }
    Ok((argv, warnings))
}

#[derive(Clone, Copy, PartialEq)]
enum DataFlag {
    Data,
    Raw,
    Binary,
    Urlencode,
}

struct Piece {
    flag: DataFlag,
    text: String,
}

#[derive(Default)]
struct Walk {
    warnings: Vec<CurlWarning>,
    method: Option<String>,
    head: bool,
    upload: Option<String>,
    get: bool,
    url: Option<String>,
    headers: Vec<SavedHeader>,
    positional: Vec<String>,
    data: Vec<Piece>,
    form: Vec<SavedFormField>,
    saw_form: bool,
}

impl Walk {
    fn warn(&mut self, kind: WarningKind, message: Message, params: &[(&'static str, &str)]) {
        self.warnings.push(CurlWarning {
            kind,
            message,
            params: params.iter().map(|&(k, v)| (k, v.into())).collect(),
        });
    }

    fn header(&mut self, name: &str, value: &str) {
        self.headers.push(SavedHeader {
            name: name.to_owned(),
            value: value.to_owned(),
            enabled: true,
            description: String::new(),
        });
    }

    fn header_flag(&mut self, raw: &str) {
        if let Some((name, value)) = raw.split_once(':') {
            let name = name.trim();
            if name.is_empty() {
                self.warn(
                    WarningKind::HeaderMalformed,
                    text::API_IMPORT_HEADER_NO_NAME_BODY,
                    &[("raw", raw)],
                );
            } else {
                self.header(name, value.strip_prefix(' ').unwrap_or(value));
            }
        } else if let Some(name) = raw.strip_suffix(';') {
            // curl's `Name;` sends an empty header.
            self.header(name.trim(), "");
        } else {
            self.warn(
                WarningKind::HeaderMalformed,
                text::API_IMPORT_HEADER_NO_COLON_BODY,
                &[("raw", raw)],
            );
        }
    }

    fn form_flag(&mut self, literal: bool, raw: &str) {
        let mut field = SavedFormField {
            kind: "text".to_owned(),
            enabled: true,
            ..SavedFormField::default()
        };
        let Some((name, rest)) = raw.split_once('=') else {
            field.name = raw.to_owned();
            self.form.push(field);
            return;
        };
        field.name = name.to_owned();
        // --form-string gives `@`, `<` and `;type=` no meaning.
        if literal {
            field.value = rest.to_owned();
            self.form.push(field);
            return;
        }
        let mut segments = rest.split(';');
        let content = segments.next().unwrap_or_default();
        let mut filename = false;
        for (key, value) in segments.filter_map(|s| s.split_once('=')) {
            match key.trim() {
                "type" => field.content_type = value.to_owned(),
                "filename" => filename = true,
                _ => {}
            }
        }
        if let Some(path) = content.strip_prefix('@') {
            // Sent with no file, so Send refuses until the file is picked again.
            self.warn(
                WarningKind::UnresolvedFile,
                text::API_IMPORT_FILE_REF_BODY,
                &[("flag", "-F"), ("value", &format!("{name}=@{path}"))],
            );
            field.kind = "file".to_owned();
            field.file_name = file_name(path).to_owned();
        } else if content.starts_with('<') {
            self.warn(
                WarningKind::FormFileContent,
                text::API_IMPORT_FORM_FILE_CONTENT_BODY,
                &[("raw", raw)],
            );
            return;
        } else {
            field.value = content.to_owned();
        }
        self.form.push(field);
        if filename {
            self.warn(
                WarningKind::FormFilename,
                text::API_IMPORT_FORM_FILENAME_BODY,
                &[("raw", raw)],
            );
        }
    }

    fn user(&mut self, value: &str) {
        if value.contains("{{") {
            // Encoding would destroy the reference.
            self.header("Authorization", &format!("Basic {value}"));
            self.warn(
                WarningKind::CredentialInCommand,
                text::API_IMPORT_USER_VARIABLE_BODY,
                &[
                    ("flag", "-u/--user"),
                    ("value", value),
                    ("reference", "{{variable}}"),
                    ("example", "user:pass"),
                    ("pipe", "{{name | base64}}"),
                ],
            );
            return;
        }
        self.header(
            "Authorization",
            &format!("Basic {}", STANDARD.encode(value)),
        );
        self.warn(
            WarningKind::CredentialInCommand,
            text::API_IMPORT_CREDENTIAL_BODY,
            &[("flag", "-u/--user")],
        );
    }

    fn apply(&mut self, flag: Flag, raw: &str, value: &str) {
        let known = match flag {
            Flag::Known(known) => known,
            Flag::Ignored(_) => return,
            Flag::Warned(_) => {
                self.warn(
                    WarningKind::UnsupportedFlag,
                    text::API_IMPORT_UNSUPPORTED_FLAG_BODY,
                    &[("raw", raw)],
                );
                return;
            }
        };
        let owned = || value.to_owned();
        let piece = |flag| Piece {
            flag,
            text: owned(),
        };
        match known {
            Known::Request => self.method = Some(owned()),
            Known::Head => self.head = true,
            Known::UploadFile => self.upload = Some(owned()),
            Known::Get => self.get = true,
            Known::Url => self.url = Some(owned()),
            Known::Header => self.header_flag(value),
            Known::UserAgent => self.header("User-Agent", value),
            Known::Referer => self.header("Referer", value),
            Known::Cookie if value.contains('=') => self.header("Cookie", value),
            // Without `=` it names a cookie jar file.
            Known::Cookie => self.warn(
                WarningKind::UnsupportedFlag,
                text::API_IMPORT_COOKIE_JAR_BODY,
                &[("flag", "-b/--cookie"), ("value", value)],
            ),
            Known::User => self.user(value),
            Known::Oauth2Bearer => {
                self.header("Authorization", &format!("Bearer {value}"));
                self.warn(
                    WarningKind::CredentialInCommand,
                    text::API_IMPORT_CREDENTIAL_BODY,
                    &[("flag", "--oauth2-bearer")],
                );
            }
            Known::Json => {
                self.header("Content-Type", "application/json");
                self.header("Accept", "application/json");
                self.data.push(piece(DataFlag::Binary));
            }
            Known::Data => self.data.push(piece(DataFlag::Data)),
            Known::DataRaw => self.data.push(piece(DataFlag::Raw)),
            Known::DataBinary => self.data.push(piece(DataFlag::Binary)),
            Known::DataUrlencode => self.data.push(piece(DataFlag::Urlencode)),
            Known::Form | Known::FormString => {
                self.saw_form = true;
                self.form_flag(matches!(known, Known::FormString), value);
            }
        }
    }

    fn read(&mut self, argv: &[String]) {
        let mut args = argv.iter();
        while let Some(raw) = args.next() {
            if !raw.starts_with('-') || raw == "-" {
                self.positional.push(raw.clone());
                continue;
            }
            let (token, inline) = match raw.split_once('=') {
                Some((token, value)) if raw.starts_with("--") => (token, Some(value)),
                _ => (raw.as_str(), None),
            };
            if let Some(flag) = flags::lookup(token) {
                let value = if flag.takes_value() {
                    inline.or_else(|| args.next().map(String::as_str))
                } else {
                    None
                };
                self.apply(flag, raw, value.unwrap_or_default());
            } else if let Some(cluster) = flags::cluster(token) {
                for (token, flag) in cluster {
                    self.apply(flag, &token, "");
                }
            } else {
                // Assumed valueless: taking a value would eat the URL.
                self.warn(
                    WarningKind::UnknownFlag,
                    text::API_IMPORT_UNKNOWN_FLAG_BODY,
                    &[("raw", raw)],
                );
            }
        }
    }

    /// `-X`, then `-I`, `-T`, `-G`, then any data or form flag.
    fn resolve_method(&mut self) -> String {
        if let Some(method) = self.method.clone() {
            let upper = method.to_uppercase();
            if HTTP_METHODS.contains(&upper.as_str()) {
                return upper;
            }
            self.warn(
                WarningKind::MethodCoerced,
                text::API_IMPORT_METHOD_COERCED_BODY,
                &[("method", &method), ("fallback", "GET")],
            );
            return "GET".to_owned();
        }
        let method = if self.head {
            "HEAD"
        } else if self.upload.is_some() {
            "PUT"
        } else if !self.get && (!self.data.is_empty() || self.saw_form) {
            "POST"
        } else {
            "GET"
        };
        method.to_owned()
    }

    /// The URL; under `-G` the data pieces move into its query.
    fn resolve_url(&mut self) -> String {
        let explicit = self.url.is_some();
        let mut url = self
            .url
            .take()
            .or_else(|| self.positional.first().cloned())
            .unwrap_or_default();
        let extra = self.positional.len().saturating_sub(usize::from(!explicit));
        if extra > 0 {
            self.warnings.push(CurlWarning {
                kind: WarningKind::MultipleUrls,
                message: text::API_IMPORT_MULTIPLE_URLS_BODY,
                params: vec![("count", Arg::Count(extra as i64))],
            });
        }
        if url.is_empty() {
            self.warn(WarningKind::NoUrl, text::API_IMPORT_NO_URL_BODY, &[]);
        }
        if self.get && !self.data.is_empty() {
            let query: Vec<String> = self
                .literal_pieces()
                .into_iter()
                .map(|p| match p.flag {
                    DataFlag::Urlencode => encode_data_urlencode(&p.text),
                    _ => p.text,
                })
                .collect();
            let query = query.join("&");
            if !query.is_empty() {
                url.push(if url.contains('?') { '&' } else { '?' });
                url.push_str(&query);
            }
        }
        url
    }

    /// Takes the data pieces, warning for and dropping each that would read a local file.
    fn literal_pieces(&mut self) -> Vec<Piece> {
        let (files, literal): (Vec<Piece>, Vec<Piece>) = std::mem::take(&mut self.data)
            .into_iter()
            .partition(|p| match p.flag {
                DataFlag::Data | DataFlag::Binary => p.text.starts_with('@'),
                DataFlag::Urlencode => urlencode_reads_file(&p.text),
                DataFlag::Raw => false,
            });
        for piece in files {
            let (message, flag) = match piece.flag {
                DataFlag::Data => (text::API_IMPORT_FILE_INLINE_STRIPPED_BODY, "-d"),
                DataFlag::Binary => (text::API_IMPORT_FILE_INLINE_BODY, "--data-binary"),
                _ => (text::API_IMPORT_FILE_INLINE_BODY, "--data-urlencode"),
            };
            self.warn(
                WarningKind::DataFileInline,
                message,
                &[("flag", flag), ("value", &piece.text)],
            );
        }
        literal
    }

    fn file_body(&mut self, request: &mut SavedRequest, flag: &str, value: &str, path: &str) {
        self.warn(
            WarningKind::UnresolvedFile,
            text::API_IMPORT_FILE_REF_BODY,
            &[("flag", flag), ("value", value)],
        );
        request.body_mode = "file".to_owned();
        request.binary_file = Some(SavedFile {
            path: String::new(),
            name: file_name(path).to_owned(),
            size: 0,
        });
    }

    /// Form fields, a lone `--data-binary @path` as the file body, other data, then a bare `-T`.
    fn resolve_body(&mut self, request: &mut SavedRequest) {
        if !self.form.is_empty() {
            request.body_mode = "formdata".to_owned();
            request.form_data = std::mem::take(&mut self.form);
            return;
        }
        if let [piece] = self.data.as_slice()
            && piece.flag == DataFlag::Binary
            && let Some(path) = piece.text.strip_prefix('@')
        {
            let path = path.to_owned();
            self.file_body(request, "--data-binary", &format!("@{path}"), &path);
        } else if !self.data.is_empty() {
            let pieces = self.literal_pieces();
            self.body_from_pieces(request, &pieces);
        } else if let Some(path) = self.upload.take() {
            self.file_body(request, "-T", &path, &path);
        }
    }

    fn body_from_pieces(&mut self, request: &mut SavedRequest, pieces: &[Piece]) {
        if pieces.is_empty() {
            return;
        }
        let pairs = pieces.iter().all(|p| key_value(&p.text).is_some());
        let joined = || {
            pieces
                .iter()
                .map(|p| p.text.as_str())
                .collect::<Vec<_>>()
                .join("&")
        };
        let content_type = explicit_content_type(&self.headers).map(|v| {
            v.split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_lowercase()
        });
        let form_type = "application/x-www-form-urlencoded";
        match content_type {
            Some(kind) if !(kind == form_type && pairs) => {
                if let Some(language) = code_language(&kind) {
                    request.body_mode = "code".to_owned();
                    request.code_language = language.to_owned();
                    request.code = joined();
                } else {
                    request.body_mode = "raw".to_owned();
                    request.body = joined();
                }
            }
            None if !pairs => {
                // curl would have sent urlencoded, a raw body defaults to text: say so.
                self.header("Content-Type", form_type);
                self.warn(
                    WarningKind::ImpliedContentType,
                    text::API_IMPORT_IMPLIED_CONTENT_TYPE_BODY,
                    &[("type", form_type), ("header", "Content-Type")],
                );
                request.body_mode = "raw".to_owned();
                request.body = joined();
            }
            _ => {
                request.body_mode = "urlencoded".to_owned();
                request.url_encoded = url_encoded_rows(pieces);
            }
        }
    }
}

/// The file's name, or the whole path after a trailing `/`.
fn file_name(path: &str) -> &str {
    Some(path_base_name(path))
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
}

/// Splits the still encoded text, so an encoded `=` never reads as the separator.
fn key_value(piece: &str) -> Option<(&str, &str)> {
    piece.split_once('=').filter(|(name, _)| !name.is_empty())
}

/// `decodeURIComponent` after `+` as a space, so a re-send does not encode twice. A malformed
/// escape or bytes that are not UTF-8 keep the text as it was.
fn decode_query(text: &str) -> String {
    fn strict(text: &str) -> Option<String> {
        let mut bytes = text.bytes();
        let mut out = Vec::with_capacity(text.len());
        while let Some(byte) = bytes.next() {
            out.push(match byte {
                b'+' => b' ',
                b'%' => {
                    let mut digit = || char::from(bytes.next()?).to_digit(16);
                    (digit()? * 16 + digit()?) as u8
                }
                other => other,
            });
        }
        String::from_utf8(out).ok()
    }
    strict(text).unwrap_or_else(|| text.to_owned())
}

/// `-d` pieces are wire-ready, so `&` separates fields; a `--data-urlencode` value is literal.
fn url_encoded_rows(pieces: &[Piece]) -> Vec<SavedField> {
    let row = |name: String, value: String| SavedField {
        name,
        value,
        enabled: true,
        description: String::new(),
    };
    let mut rows = Vec::new();
    for piece in pieces {
        if piece.flag == DataFlag::Urlencode {
            let (name, value) = key_value(&piece.text).unwrap_or_default();
            rows.push(row(name.to_owned(), value.to_owned()));
        } else {
            rows.extend(piece.text.split('&').map(|sub| {
                let (name, value) = key_value(sub).unwrap_or_default();
                row(decode_query(name), decode_query(value))
            }));
        }
    }
    rows
}

fn code_language(content_type: &str) -> Option<&'static str> {
    Some(match content_type {
        "application/json" => "json",
        "application/xml" | "text/xml" => "xml",
        "text/html" => "html",
        "application/javascript" | "text/javascript" => "javascript",
        other if other.ends_with("+json") => "json",
        other if other.ends_with("+xml") => "xml",
        _ => return None,
    })
}

/// What `-G --data-urlencode` puts on the query, as curl 8.5.0 does: space is `+`, hex is lower
/// case and only `A-Za-z0-9-._~` pass.
fn encode_data_urlencode(text: &str) -> String {
    let (name, content) = text.split_once('=').unwrap_or(("", text));
    let mut encoded = String::new();
    for byte in content.bytes() {
        match byte {
            b' ' => encoded.push('+'),
            b'-' | b'.' | b'_' | b'~' => encoded.push(char::from(byte)),
            _ if byte.is_ascii_alphanumeric() => encoded.push(char::from(byte)),
            _ => encoded.push_str(&format!("%{byte:02x}")),
        }
    }
    if name.is_empty() {
        encoded
    } else {
        format!("{name}={encoded}")
    }
}

fn urlencode_reads_file(value: &str) -> bool {
    if value.starts_with('@') || value.starts_with("=@") {
        return true;
    }
    value
        .find('@')
        .is_some_and(|at| value.find('=').is_none_or(|eq| at < eq))
}

/// Reads a pasted command. The error is an unfinished quote or escape.
pub fn parse_curl(command: &str) -> Result<ParsedCurl, &'static str> {
    let (argv, warnings) = tokenize(command)?;
    let mut walk = Walk {
        warnings,
        ..Walk::default()
    };
    walk.read(&argv);
    let mut request = SavedRequest {
        method: walk.resolve_method(),
        url: walk.resolve_url(),
        body_mode: "none".to_owned(),
        code_language: "json".to_owned(),
        ..SavedRequest::default()
    };
    walk.resolve_body(&mut request);
    request.headers = walk.headers;
    Ok(ParsedCurl {
        request,
        warnings: walk.warnings,
    })
}

/// A resolved request as a curl command; unresolved `{{ }}` references stay verbatim, so a masked
/// form is still copyable. `default_content_type` is the body mode's, `""` for none.
pub fn to_curl(
    method: &str,
    url: &str,
    headers: &[httpclient::Header],
    body: &httpclient::Body,
    default_content_type: &str,
) -> String {
    let inferred = if body.mode == "none" { "GET" } else { "POST" };
    let multipart = |value: &str| {
        value
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .eq_ignore_ascii_case("multipart/form-data")
    };
    let content_type = |name: &str| name.trim().eq_ignore_ascii_case("content-type");
    let headers: Vec<_> = headers
        .iter()
        .filter(|h| !(body.mode == "formdata" && content_type(&h.name) && multipart(&h.value)))
        .collect();
    let mut flags: Vec<(&str, String)> = headers
        .iter()
        .map(|h| ("-H", format!("{}: {}", h.name, h.value)))
        .collect();
    if !headers.iter().any(|h| content_type(&h.name)) {
        if body.mode == "file" {
            // The empty value removes the header curl adds on its own for a bare `--data-binary`.
            flags.push(("-H", "Content-Type:".to_owned()));
        } else if body.mode != "none" && body.mode != "formdata" && !default_content_type.is_empty()
        {
            flags.push(("-H", format!("Content-Type: {default_content_type}")));
        }
    }
    match body.mode.as_str() {
        "raw" => flags.push(("--data-raw", body.raw.clone())),
        "code" => flags.push(("--data-raw", body.code.clone())),
        "urlencoded" => {
            let encoded = body
                .url_encoded
                .iter()
                .map(|f| {
                    format!(
                        "{}={}",
                        template::query_escape(&f.name),
                        template::query_escape(&f.value)
                    )
                })
                .collect::<Vec<_>>()
                .join("&");
            flags.push(("--data-raw", encoded));
        }
        "formdata" => {
            for f in &body.form_data {
                if f.kind == "file" {
                    let kind = match f.content_type.as_str() {
                        "" => String::new(),
                        t => format!(";type={t}"),
                    };
                    flags.push(("-F", format!("{}=@{}{kind}", f.name, f.path)));
                } else if !f.content_type.is_empty()
                    && !f.value.starts_with(['@', '<'])
                    && !f.value.contains(';')
                {
                    let value = format!("{}={};type={}", f.name, f.value, f.content_type);
                    flags.push(("-F", value));
                } else {
                    // `-F` reads a leading `@` or `<`, which `--form-string` does not.
                    flags.push(("--form-string", format!("{}={}", f.name, f.value)));
                }
            }
        }
        "file" => flags.push(("--data-binary", format!("@{}", body.file))),
        _ => {}
    }
    let mut first = vec!["curl".to_owned(), "-L".to_owned()];
    if !method.eq_ignore_ascii_case(inferred) {
        first.extend(["-X".to_owned(), method.to_owned()]);
    }
    first.push(url.to_owned());
    let mut lines = vec![
        first
            .iter()
            .map(|w| shell_words::quote(w))
            .collect::<Vec<_>>()
            .join(" "),
    ];
    lines.extend(
        flags
            .iter()
            .map(|(flag, value)| format!("{flag} {}", shell_words::quote(value))),
    );
    lines.join(" \\\n  ")
}
