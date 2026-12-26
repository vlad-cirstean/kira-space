//! One screenshot run: each step read, drawn in the background and handed to the backend.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use gpui::{
    App, AppContext as _, AsyncApp, Bounds, ClipboardItem, Context, Entity, Image, ImageFormat,
    Pixels, SharedString, SvgRenderer, TextSystem, WeakEntity, Window,
};
use gpui_component::ActiveTheme as _;
use kira_core::announce::announce;
use kira_core::clock::Clock;
use kira_core::layout::LayoutStore;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_i18n::Arg;
use kira_i18n::format::bytes;
use kira_i18n::messages::catalog::studio;
use kira_query::client;
use kira_query::client::CallError;
use kira_query::error::error_text;
use kira_studio::celleditor::{self as cells, CellFormat};
use kira_studio::page::TypeClass;
use kira_ui::scale::Leading;
use kira_wire::bridge::*;
use kira_wire::proof::{Detail, StepDetail, ViewState};

use super::super::saved::{self, ViewStates};
use super::super::step::{self, DocsOpen, StepView};
use super::frame::{Dock, Inks, Query, Shot, Step, Tab};
use super::{encode, frame};
use crate::celleditor::{Selected, auto_label};
use crate::view::{say, say_with};

/// How long the strip of a finished run stays.
const SHOWN: Duration = Duration::from_millis(10_000);
/// The query box never shows more text than this.
const QUERY_CHARS: usize = 20_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Copy,
    CopyAll,
    SaveAll,
}

pub(super) enum Outcome {
    Saved {
        count: usize,
        path: String,
        folder: String,
    },
    Copied(usize),
    Failed(String),
}

/// What the window shows as a run starts.
pub(in super::super) struct Source {
    pub detail: Detail,
    /// The box of the pane the picture shows.
    pub pane: Bounds<Pixels>,
    /// The tab on screen.
    pub active: i64,
    pub stale: Option<String>,
    pub states: Entity<ViewStates>,
    pub view: Entity<StepView>,
    pub layout: Entity<LayoutStore>,
}

/// Draws a picture's SVG into its PNG.
type Encode = fn(&str, (f32, f32), f32) -> anyhow::Result<Vec<u8>>;

pub(in super::super) struct ShotRun {
    /// [`encode::png`]; a test sets one that fails.
    encode: Encode,
    /// `None` until the backend answers; a failed answer means one image.
    pub(super) multi_image: Option<bool>,
    pub(super) location: Option<ProofShotLocation>,
    running: bool,
    pub(super) outcome: Option<Outcome>,
    hide: Debounce<ShotRun>,
}

/// One run's fixed facts.
struct Job {
    source: Source,
    scale: f32,
    system: Arc<TextSystem>,
    /// Decodes a step's picture, as the window does.
    svg: SvgRenderer,
    /// The cell the dock of the tab on screen holds.
    cell: Option<(Selected, SharedString)>,
    /// What the tab on screen has closed.
    docs: Option<DocsOpen>,
    encode: Encode,
}

impl ShotRun {
    pub(in super::super) fn new(cx: &mut Context<Self>) -> Self {
        let call = client::call(PROOF_SERVICE_SHOT_CLIPBOARD, [], cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.multi_image = Some(answer.is_ok_and(|a| a.multi_image));
                cx.notify();
            })
            .ok();
        })
        .detach();
        let mut this = Self {
            encode: encode::png,
            multi_image: None,
            location: None,
            running: false,
            outcome: None,
            hide: Debounce::new(SHOWN),
        };
        this.read_location(cx);
        this
    }

    pub(in super::super) fn running(&self) -> bool {
        self.running
    }

    pub(super) fn read_location(&mut self, cx: &mut Context<Self>) {
        let call = client::call(PROOF_SERVICE_SHOT_LOCATION, [], cx);
        cx.spawn(async move |this, cx| {
            let location = call.wait().await.ok();
            this.update(cx, |this, cx| {
                this.location = location;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn choose_location(&mut self, cx: &mut Context<Self>) {
        let call = client::call(PROOF_SERVICE_CHOOSE_SHOT_LOCATION, [], cx);
        cx.spawn(async move |this, cx| {
            let chosen = call.wait().await;
            this.update(cx, |this, cx| {
                match chosen {
                    Ok(chosen) if !chosen.canceled => this.location = Some(chosen.location),
                    Ok(_) => {}
                    Err(error) => this.fail(error_text(&error), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn reset_location(&mut self, cx: &mut Context<Self>) {
        let call = client::call(PROOF_SERVICE_RESET_SHOT_LOCATION, [], cx);
        cx.spawn(async move |this, cx| {
            let location = call.wait().await;
            this.update(cx, |this, cx| {
                match location {
                    Ok(location) => this.location = Some(location),
                    Err(error) => this.fail(error_text(&error), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.hide.cancel();
        self.outcome = None;
        cx.notify();
    }

    pub(super) fn reveal(&mut self, cx: &mut Context<Self>) {
        let Some(Outcome::Saved { folder, .. }) = &self.outcome else {
            return;
        };
        let args = ProofShotFolderArgs {
            folder_id: folder.clone(),
        };
        let call = client::call(PROOF_SERVICE_REVEAL_SHOT_FOLDER, (args,), cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = call.wait().await {
                this.update(cx, |this, cx| this.fail(error_text(&error), cx))
                    .ok();
            }
        })
        .detach();
    }

    fn fail(&mut self, why: String, cx: &mut Context<Self>) {
        self.hide.cancel();
        announce(why.clone(), cx);
        self.outcome = Some(Outcome::Failed(why));
        cx.notify();
    }

    pub(super) fn start(
        &mut self,
        mode: Mode,
        source: Source,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.running {
            return;
        }
        if source.detail.current.steps.is_empty() {
            let why = say(studio::PROOF_SHOT_NONE_ERROR, cx).to_string();
            self.fail(why, cx);
            return;
        }
        let (cell, docs) = source.view.update(cx, |view, cx| view.settle(cx));
        let job = Job {
            source,
            scale: window.scale_factor(),
            system: cx.text_system().clone(),
            svg: cx.svg_renderer(),
            cell,
            docs,
            encode: self.encode,
        };
        self.running = true;
        self.hide.cancel();
        self.outcome = None;
        cx.notify();
        // Detached: a window closed mid-run still drops what it opened in the backend.
        cx.spawn(async move |this, cx| {
            let outcome = match mode {
                Mode::Copy => copy(&job, &this, cx).await,
                Mode::CopyAll => copy_all(&job, &this, cx).await,
                Mode::SaveAll => save_all(&job, &this, cx).await,
            };
            this.update(cx, |this, cx| this.finish(mode, outcome, cx))
                .ok();
        })
        .detach();
    }

    fn finish(&mut self, mode: Mode, outcome: Result<Outcome, String>, cx: &mut Context<Self>) {
        self.running = false;
        match outcome {
            Ok(outcome) => {
                let words = match &outcome {
                    Outcome::Saved { count, path, .. } => saved_words(*count, path, cx),
                    Outcome::Copied(_) if mode == Mode::Copy => {
                        say(studio::PROOF_SHOT_COPIED_ANNOUNCE, cx).to_string()
                    }
                    Outcome::Copied(count) => copied_words(*count, cx),
                    Outcome::Failed(why) => why.clone(),
                };
                announce(words, cx);
                // One copied tab has no strip.
                if mode != Mode::Copy {
                    self.outcome = Some(outcome);
                    self.hide.call(cx, |this, cx| this.dismiss(cx));
                }
            }
            Err(why) if mode == Mode::Copy => announce(why, cx),
            Err(why) => self.fail(why, cx),
        }
        cx.notify();
    }
}

pub(super) fn saved_words(count: usize, path: &str, cx: &App) -> String {
    let args = [
        ("count", Arg::from(count as i64)),
        ("path", Arg::from(path)),
    ];
    say_with(studio::PROOF_SHOT_SAVED_ALL_STATUS, &args, cx)
}

pub(super) fn copied_words(count: usize, cx: &App) -> String {
    let args = [("count", Arg::from(count as i64))];
    say_with(studio::PROOF_SHOT_COPIED_ALL_STATUS, &args, cx)
}

fn failed(error: &str, cx: &App) -> String {
    t(
        cx,
        studio::PROOF_SHOT_FAILED_ERROR,
        &[("error", Arg::from(error))],
    )
}

/// The run's error words for a refused call.
fn refused(error: &CallError, cx: &mut AsyncApp) -> String {
    let text = error_text(error);
    cx.update(|cx| failed(&text, cx))
}

fn gone<T>(_: T) -> String {
    "the window closed".to_owned()
}

/// The saved view of `ordinal`, once the revision's views are read.
async fn view_state(job: &Job, ordinal: i64, cx: &mut AsyncApp) -> ViewState {
    loop {
        let (state, lost) = cx.update(|cx| {
            let states = job.source.states.read(cx);
            (states.step(ordinal), states.failed)
        });
        match state {
            Some(state) => return state,
            None if lost => return ViewState::default(),
            None => {
                cx.background_executor()
                    .timer(Duration::from_millis(20))
                    .await;
            }
        }
    }
}

/// The colours of the query's part that its box can show.
fn query(step: &StepDetail, saved: &ViewState, cx: &mut App) -> Option<Query> {
    if step.query.is_empty() {
        return None;
    }
    let height = step::query_height(&step.query);
    let scroll = saved.query_scroll_top as f32;
    // Wrapping only lowers how many source lines fit.
    let lines = ((scroll + height) / f32::from(Leading::L18.px())).ceil() as usize + 1;
    let head: Vec<&str> = step.query.split('\n').take(lines).collect();
    let mut text = super::words::expand_tabs(&head.join("\n"));
    if let Some((end, _)) = text.char_indices().nth(QUERY_CHARS) {
        text.truncate(end);
    }
    let inks: Inks = step::language(&step.language)
        .highlights(&text, cx)
        .into_iter()
        .filter_map(|(range, style)| Some((range, style.color?)))
        .collect();
    Some(Query {
        text,
        inks,
        height,
        scroll,
    })
}

/// The dock of `step`: the live cell of the tab on screen, else the saved one of a tab whose
/// dock was opened.
fn dock(job: &Job, step: &StepDetail, saved: &ViewState, cx: &App) -> Option<Dock> {
    let (name, row, data_type, value, format) = if step.ordinal == job.source.active {
        let (cell, format) = job.cell.as_ref()?;
        (
            cell.name.clone(),
            cell.row,
            cell.data_type.clone(),
            cell.value.clone(),
            format.clone(),
        )
    } else {
        if !job.source.states.read(cx).shown.contains(&step.ordinal) {
            return None;
        }
        let table = super::super::page::table(&step.data)?;
        let selection = saved.selection.as_ref()?;
        let selection =
            saved::selection_restored(selection, table.row_count as u64, table.columns.len())?;
        let at = selection.head()?;
        let row = usize::try_from(at.row).ok()?;
        let column = table.columns.get(at.column)?;
        let chunk = table.chunks.get(at.column)?;
        let value = (!chunk.is_null(row)).then(|| chunk.text(row).into_owned());
        let format = cells::detect(&cells::DetectInput {
            text: value.as_deref().unwrap_or_default(),
            type_class: TypeClass::Text,
            column: &column.name,
        })
        .first()
        .map_or(CellFormat::Text, |guess| guess.format);
        (
            column.name.clone(),
            row,
            column.data_type.clone(),
            value,
            auto_label(format, cx),
        )
    };
    let target = [
        ("target", Arg::from(format!(".{name}"))),
        ("row", Arg::from(row as i64 + 1)),
    ];
    let layout = job.source.layout.read(cx).layout(cx);
    Some(Dock {
        height: layout.panel.cell_editor.height as f32,
        target: say_with(studio::CELL_EDITOR_TARGET_LABEL, &target, cx),
        data_type,
        status: value.as_ref().map_or_else(
            || say(studio::COMMON_NULL_VALUE_LABEL, cx).to_string(),
            |value| bytes(value.len() as f64),
        ),
        format: format.to_string(),
        value,
    })
}

/// The PNG of the step at `index`, the tab selection drawn on it.
async fn shoot(job: &Job, index: usize, cx: &mut AsyncApp) -> Result<Vec<u8>, String> {
    let detail = &job.source.detail;
    let ordinal = detail.current.steps[index].ordinal;
    let args = ProofStepArgs {
        session_id: detail.id.clone(),
        rev: detail.current.rev,
        ordinal,
    };
    let call = cx.update(|cx| client::call(PROOF_SERVICE_STEP, (args,), cx));
    let read = call.wait().await;
    let saved = view_state(job, ordinal, cx).await;
    let shot = cx.update(|cx| {
        let step = match read {
            Ok(step) => Ok(Step {
                query: query(&step, &saved, cx),
                dock: dock(job, &step, &saved, cx),
                docs: (step.ordinal == job.source.active)
                    .then(|| job.docs.clone())
                    .flatten(),
                detail: step,
                saved,
            }),
            Err(error) => Err(error_text(&error)),
        };
        let pane = job.source.pane.size;
        let tabs = detail.current.steps.iter().map(|s| Tab {
            label: format!("#{} {}", s.ordinal, s.description),
            icon: step::step_icon(&s.view),
        });
        Shot {
            size: (f32::from(pane.width), f32::from(pane.height)),
            text_size: f32::from(cx.theme().font_size),
            locale: Clock::locale(cx).clone(),
            stale: job.source.stale.clone(),
            summary: detail.summary.clone(),
            tabs: tabs.collect(),
            active: index,
            step,
        }
    });
    let (system, svg_renderer, scale) = (job.system.clone(), job.svg.clone(), job.scale);
    let encode = job.encode;
    cx.background_spawn(async move {
        let svg = frame::draw(&shot, system, svg_renderer);
        encode(&svg, shot.size, scale)
    })
    .await
    // Raw: each run words the failure once.
    .map_err(|error| error.to_string())
}

fn base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn name(job: &Job, index: usize) -> String {
    let steps = &job.source.detail.current.steps;
    encode::file_name(index + 1, steps.len(), &steps[index].description)
}

async fn copy(job: &Job, this: &WeakEntity<ShotRun>, cx: &mut AsyncApp) -> Result<Outcome, String> {
    let steps = &job.source.detail.current.steps;
    let index = steps
        .iter()
        .position(|s| s.ordinal == job.source.active)
        .unwrap_or_default();
    let png = shoot(job, index, cx)
        .await
        .map_err(|why| cx.update(|cx| failed(&why, cx)))?;
    this.upgrade().ok_or(()).map_err(gone)?;
    cx.update(|cx| {
        let image = Image::from_bytes(ImageFormat::Png, png);
        cx.write_to_clipboard(ClipboardItem::new_image(&image));
    });
    Ok(Outcome::Copied(1))
}

async fn add_all(
    job: &Job,
    clip: &str,
    this: &WeakEntity<ShotRun>,
    cx: &mut AsyncApp,
) -> Result<usize, String> {
    for index in 0..job.source.detail.current.steps.len() {
        this.upgrade().ok_or(()).map_err(gone)?;
        let png = shoot(job, index, cx)
            .await
            .map_err(|why| cx.update(|cx| failed(&why, cx)))?;
        let args = ProofAddShotClipArgs {
            clip_id: clip.to_owned(),
            filename: name(job, index),
            png_base64: base64(&png),
        };
        let call = cx.update(|cx| client::call(PROOF_SERVICE_ADD_SHOT_CLIP, (args,), cx));
        if let Err(error) = call.wait().await {
            return Err(refused(&error, cx));
        }
    }
    let args = ProofShotClipArgs {
        clip_id: clip.to_owned(),
    };
    let call = cx.update(|cx| client::call(PROOF_SERVICE_COMMIT_SHOT_CLIP, (args,), cx));
    match call.wait().await {
        Ok(committed) => Ok(usize::try_from(committed.count).unwrap_or_default()),
        Err(error) => Err(refused(&error, cx)),
    }
}

async fn copy_all(
    job: &Job,
    this: &WeakEntity<ShotRun>,
    cx: &mut AsyncApp,
) -> Result<Outcome, String> {
    let call = cx.update(|cx| client::call(PROOF_SERVICE_OPEN_SHOT_CLIP, [], cx));
    let clip = match call.wait().await {
        Ok(clip) => clip.id,
        Err(error) => return Err(refused(&error, cx)),
    };
    let added = add_all(job, &clip, this, cx).await;
    let args = ProofShotClipArgs { clip_id: clip };
    let call = cx.update(|cx| client::call(PROOF_SERVICE_CLOSE_SHOT_CLIP, (args,), cx));
    // The batch is dropped or committed already; the run's own outcome stands.
    call.wait().await.ok();
    added.map(Outcome::Copied)
}

async fn save_all(
    job: &Job,
    this: &WeakEntity<ShotRun>,
    cx: &mut AsyncApp,
) -> Result<Outcome, String> {
    let args = ProofOpenShotFolderArgs {
        session_name: job.source.detail.name.clone(),
    };
    let call = cx.update(|cx| client::call(PROOF_SERVICE_OPEN_SHOT_FOLDER, (args,), cx));
    let folder = match call.wait().await {
        Ok(folder) => folder,
        Err(error) => return Err(refused(&error, cx)),
    };
    let total = job.source.detail.current.steps.len();
    let mut done = 0;
    let mut why = None;
    for index in 0..total {
        if this.upgrade().is_none() {
            why = Some(gone(()));
            break;
        }
        let saved = match shoot(job, index, cx).await {
            Ok(png) => {
                let args = ProofSavePngToArgs {
                    folder_id: folder.id.clone(),
                    filename: name(job, index),
                    png_base64: base64(&png),
                };
                let call = cx.update(|cx| client::call(PROOF_SERVICE_SAVE_PNG_TO, (args,), cx));
                call.wait().await.map(|_| ()).map_err(|e| error_text(&e))
            }
            Err(error) => Err(error),
        };
        match saved {
            Ok(()) => done += 1,
            Err(error) => {
                why = Some(error);
                break;
            }
        }
    }
    let args = ProofShotFolderArgs {
        folder_id: folder.id.clone(),
    };
    let call = cx.update(|cx| client::call(PROOF_SERVICE_CLOSE_SHOT_FOLDER, (args,), cx));
    call.wait().await.ok();
    let Some(why) = why else {
        return Ok(Outcome::Saved {
            count: done,
            path: folder.path,
            folder: folder.id,
        });
    };
    Err(cx.update(|cx| {
        if done == 0 {
            return failed(&why, cx);
        }
        let args = [
            ("count", Arg::from(done as i64)),
            ("total", Arg::from(total as i64)),
            ("error", Arg::from(why.as_str())),
        ];
        say_with(studio::PROOF_SHOT_SAVED_PARTIAL_ERROR, &args, cx)
    }))
}

#[cfg(test)]
mod tests;
