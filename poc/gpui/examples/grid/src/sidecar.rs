//! Pages from the Go sidecar, kept columnar as received. Text is built only for painted cells.

use std::collections::HashMap;
use std::ops::Range;
use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use gpui::{AppContext as _, Context};
use serde::{Deserialize, Deserializer, Serialize};

use crate::grid::Table;
use crate::source::{Cell, ColumnInfo, Source};

const PAGE_SIZE: usize = 1000;
const MAX_PAGES: usize = 32;
const TABLE_PATH: &str = "database:main/table:rows";
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Serialize)]
#[serde(tag = "mode", rename_all = "lowercase")]
enum Cursor {
    Offset { offset: usize },
    After { token: String },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReadRequest<'a> {
    path: &'a str,
    page_size: usize,
    cursor: Cursor,
}

#[derive(Deserialize)]
struct ReadResponse {
    page: Page,
}

#[derive(Deserialize)]
struct CountResponse {
    value: usize,
}

#[derive(Deserialize)]
struct ErrorBody {
    error: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ColumnMeta {
    name: String,
    type_class: String,
    nullable: bool,
    is_primary_key: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Position {
    next_token: Option<String>,
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(rename = "Data", deserialize_with = "base64_bytes")]
    data: Vec<u8>,
    #[serde(rename = "Offsets")]
    offsets: Vec<u32>,
    #[serde(rename = "Nulls", deserialize_with = "base64_bytes")]
    nulls: Vec<u8>,
}

#[derive(Deserialize)]
pub struct Page {
    #[serde(rename = "Columns")]
    columns: Vec<ColumnMeta>,
    #[serde(rename = "Chunks")]
    chunks: Vec<Chunk>,
    #[serde(rename = "Position")]
    position: Position,
}

fn base64_bytes<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
    let text = Option::<String>::deserialize(d)?.unwrap_or_default();
    STANDARD.decode(text).map_err(serde::de::Error::custom)
}

impl Page {
    fn cell(&self, row_in_page: usize, col: usize) -> Cell {
        let Some(chunk) = self.chunks.get(col) else {
            return Cell::Null;
        };
        if chunk
            .nulls
            .get(row_in_page >> 3)
            .is_some_and(|byte| byte & (1 << (row_in_page & 7)) != 0)
        {
            return Cell::Null;
        }
        match (
            chunk.offsets.get(row_in_page),
            chunk.offsets.get(row_in_page + 1),
        ) {
            (Some(&from), Some(&to)) => Cell::Text(
                String::from_utf8_lossy(&chunk.data[from as usize..to as usize])
                    .into_owned()
                    .into(),
            ),
            _ => Cell::Null,
        }
    }
}

#[derive(Clone)]
struct Client {
    agent: ureq::Agent,
    base: String,
}

impl Client {
    fn post<B: Serialize, R: for<'de> Deserialize<'de>>(
        &self,
        route: &str,
        body: &B,
    ) -> Result<R, String> {
        let payload = serde_json::to_vec(body).map_err(|e| e.to_string())?;
        let mut resp = self
            .agent
            .post(format!("{}/{route}", self.base))
            .header("Content-Type", "application/json")
            .send(&payload[..])
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| e.to_string())?;
        if status.is_success() {
            serde_json::from_str(&text).map_err(|e| e.to_string())
        } else {
            let msg = serde_json::from_str::<ErrorBody>(&text).map_or(text, |b| b.error);
            Err(format!("{status}: {msg}"))
        }
    }

    fn read(&self, cursor: Cursor) -> Result<Page, String> {
        let req = ReadRequest {
            path: TABLE_PATH,
            page_size: PAGE_SIZE,
            cursor,
        };
        self.post::<_, ReadResponse>("read", &req).map(|r| r.page)
    }

    fn count(&self) -> Result<usize, String> {
        let req = serde_json::json!({ "path": TABLE_PATH });
        self.post::<_, CountResponse>("count", &req)
            .map(|r| r.value)
    }
}

pub struct SidecarSource {
    client: Client,
    rows: usize,
    columns: Vec<ColumnInfo>,
    pages: HashMap<usize, Page>,
    visible: Range<usize>,
    in_flight: bool,
    error: Option<String>,
}

impl SidecarSource {
    /// Blocks: the count and the first page must arrive before the table opens.
    pub fn connect(url: &str) -> Result<Self, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(TIMEOUT))
            .build()
            .into();
        let client = Client {
            agent,
            base: url.trim_end_matches('/').to_owned(),
        };
        let rows = client.count()?;
        let first = client.read(Cursor::Offset { offset: 0 })?;
        let columns = first
            .columns
            .iter()
            .map(|c| ColumnInfo {
                name: c.name.clone().into(),
                numeric: c.type_class == "number",
                nullable: c.nullable,
                primary_key: c.is_primary_key,
            })
            .collect();
        let pages = HashMap::from([(0, first)]);
        Ok(Self {
            client,
            rows,
            columns,
            pages,
            visible: 0..0,
            in_flight: false,
            error: None,
        })
    }

    pub fn row_count(&self) -> usize {
        self.rows
    }

    pub fn columns(&self) -> &[ColumnInfo] {
        &self.columns
    }

    pub fn problem(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn cell(&self, row: usize, col: usize) -> Cell {
        match self.pages.get(&(row / PAGE_SIZE)) {
            Some(page) => page.cell(row % PAGE_SIZE, col),
            None => Cell::Loading,
        }
    }

    /// Pages the visible rows touch plus one on each side, nearest the first visible row first.
    fn wanted(&self) -> Vec<usize> {
        if self.visible.is_empty() {
            return Vec::new();
        }
        let last_page = (self.rows - 1) / PAGE_SIZE;
        let first = (self.visible.start / PAGE_SIZE).saturating_sub(1);
        let last = ((self.visible.end - 1) / PAGE_SIZE + 1).min(last_page);
        let mid = self.visible.start / PAGE_SIZE;
        let mut wanted: Vec<usize> = (first..=last)
            .filter(|p| !self.pages.contains_key(p))
            .collect();
        wanted.sort_by_key(|p| p.abs_diff(mid));
        wanted
    }

    /// A neighbour reached by token uses the keyset path; a jump uses an offset.
    fn cursor_for(&self, page: usize) -> Cursor {
        let token = page
            .checked_sub(1)
            .and_then(|prev| self.pages.get(&prev))
            .and_then(|p| p.position.next_token.clone());
        match token {
            Some(token) => Cursor::After { token },
            None => Cursor::Offset {
                offset: page * PAGE_SIZE,
            },
        }
    }

    fn evict(&mut self) {
        let mid = self.visible.start / PAGE_SIZE;
        while self.pages.len() > MAX_PAGES {
            let Some(&farthest) = self.pages.keys().max_by_key(|p| p.abs_diff(mid)) else {
                break;
            };
            self.pages.remove(&farthest);
        }
    }
}

pub fn visible_changed(t: &mut Table, range: Range<usize>, cx: &mut Context<Table>) {
    if let Source::Sidecar(s) = &mut t.delegate_mut().source {
        s.visible = range;
        s.error = None;
    }
    pump(t, cx);
}

/// Starts the next missing page. One request runs at a time; when it ends, the pages the current
/// range needs are chosen again, so a fast scroll skips the pages it passed.
fn pump(t: &mut Table, cx: &mut Context<Table>) {
    let Source::Sidecar(s) = &mut t.delegate_mut().source else {
        return;
    };
    if s.in_flight || s.error.is_some() {
        return;
    }
    let Some(&page) = s.wanted().first() else {
        return;
    };
    let cursor = s.cursor_for(page);
    let by_token = matches!(cursor, Cursor::After { .. });
    let client = s.client.clone();
    s.in_flight = true;
    cx.spawn(async move |this, cx| {
        let started = Instant::now();
        let result = cx
            .background_spawn(async move { client.read(cursor) })
            .await;
        let took = started.elapsed();
        let _ = this.update(cx, |t, cx| {
            if let Source::Sidecar(s) = &mut t.delegate_mut().source {
                s.in_flight = false;
                match result {
                    Ok(loaded) => {
                        eprintln!(
                            "sidecar: page {page} by {} in {:.1} ms",
                            if by_token { "token" } else { "offset" },
                            took.as_secs_f64() * 1000.0
                        );
                        s.pages.insert(page, loaded);
                        s.evict();
                    }
                    Err(message) => s.error = Some(message),
                }
            }
            pump(t, cx);
            cx.notify();
        });
    })
    .detach();
}
