//! Can `gpui-component`'s editor stand in for Monaco? One window, one text, flags for each case.

mod blame;
mod compare;
mod script;
mod syntax;

use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    process::exit,
    rc::Rc,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use gpui::{
    App, AppContext as _, Context, Entity, FontFeatures, IntoElement, KeyBinding,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, px,
};
use gpui_component::{
    diff::{Diff, DiffAnnotation, DiffLinePosition, DiffMode, DiffSide, DiffState},
    highlighter::{Diagnostic, DiagnosticSeverity},
    input::{Editor, EditorState, GutterStyle, InputEvent, Position, Redo},
};
use harness::{
    Tokens,
    hook::{self, Node},
};

const DEFAULT_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/orders.sql");
const USAGE: &str = "usage: editor [--file P] [--repeat-to MB] [--problem] [--readonly] \
[--no-wrap] [--folding] [--diff P] [--unified] [--blame LINE] [--keys LIST] [--bench] [--dump P] [--exit]";
/// Digits the web gutter reserves (`lineNumbersMinChars` in the Monaco options).
const LINE_NUMBER_MIN_CHARS: f32 = 5.0;
/// Digits the library sizes its gutter for with a short text.
const LIBRARY_GUTTER_DIGITS: f32 = 3.0;
const LIBRARY_GUTTER_PAD: f32 = 6.0;
/// Advance of the data font in em.
const MONO_ADVANCE: f32 = 0.6;
/// Space between the line numbers and the text: Monaco `lineDecorationsWidth` plus glyph margin.
const GUTTER_GAP: f32 = 10.0;
const PROBLEM_MARKER: &str = "-- broken";
const HIGHLIGHT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Args {
    file: Option<PathBuf>,
    repeat_to: Option<usize>,
    problem: bool,
    readonly: bool,
    no_wrap: bool,
    folding: bool,
    diff: Option<PathBuf>,
    unified: bool,
    blame: Option<u32>,
    keys: Option<String>,
    bench: bool,
    dump: Option<PathBuf>,
    exit: bool,
}

fn fail(message: impl std::fmt::Display) -> ! {
    eprintln!("editor: {message}\n{USAGE}");
    exit(2)
}

impl Args {
    fn parse() -> Self {
        let mut args = Args::default();
        let mut it = std::env::args().skip(1);
        while let Some(flag) = it.next() {
            let mut value = || {
                it.next()
                    .unwrap_or_else(|| fail(format!("{flag} needs a value")))
            };
            match flag.as_str() {
                "--file" => args.file = Some(value().into()),
                "--repeat-to" => {
                    let mb = value();
                    args.repeat_to = Some(
                        mb.parse()
                            .unwrap_or_else(|_| fail(format!("--repeat-to {mb}: not a number"))),
                    );
                }
                "--problem" => args.problem = true,
                "--readonly" => args.readonly = true,
                "--no-wrap" => args.no_wrap = true,
                "--folding" => args.folding = true,
                "--diff" => args.diff = Some(value().into()),
                "--unified" => args.unified = true,
                "--blame" => {
                    let n = value();
                    args.blame = Some(match n.parse() {
                        Ok(line) if line > 0 => line,
                        _ => fail(format!("--blame {n}: want a line number from 1")),
                    });
                }
                "--keys" => args.keys = Some(value()),
                "--bench" => args.bench = true,
                "--dump" => args.dump = Some(value().into()),
                "--exit" => args.exit = true,
                other => fail(format!("unknown argument {other}")),
            }
        }
        args
    }
}

/// One `metric:` line on stderr, milliseconds since `start`.
fn metric(name: &str, start: Instant) {
    eprintln!(
        "metric: {name} {:.0} ms",
        start.elapsed().as_secs_f64() * 1e3
    );
}

fn rss_line() -> String {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |key: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(key))
            .and_then(|v| v.trim().strip_suffix("kB"))
            .and_then(|v| v.trim().parse::<u64>().ok())
            .map(|kb| kb / 1024)
    };
    match (field("VmRSS:"), field("VmHWM:")) {
        (Some(now), Some(peak)) => format!("metric: rss {now} MB, peak {peak} MB"),
        _ => "metric: rss unavailable".into(),
    }
}

/// Text of `path`, repeated until it reaches `repeat_to` MB.
fn load(path: &PathBuf, repeat_to: Option<usize>) -> Result<String> {
    let mut text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    if let Some(mb) = repeat_to {
        if !text.ends_with('\n') {
            text.push('\n');
        }
        let target = mb * 1024 * 1024;
        let unit = text.clone();
        text.reserve(target.saturating_sub(unit.len()));
        while text.len() < target {
            text.push_str(&unit);
        }
    }
    Ok(text)
}

fn bench(text: &str) -> Result<()> {
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_sequel::LANGUAGE.into())?;
    let start = Instant::now();
    let tree = parser.parse(text, None).context("parse cancelled")?;
    metric("parse", start);
    eprintln!(
        "metric: bytes {}, lines {}, root errors {}",
        text.len(),
        text.lines().count(),
        tree.root_node().has_error()
    );
    Ok(())
}

enum Body {
    Edit(Entity<EditorState>),
    Comparing,
    Same,
    Diff {
        state: Entity<DiffState>,
        annotations: Vec<DiffAnnotation>,
    },
}

struct View {
    body: Body,
    readonly: bool,
    started: Instant,
    frame: Rc<Cell<bool>>,
}

/// The error marker covers the line after `-- broken`, wherever edits moved it.
fn problem(text: &str) -> Option<Diagnostic> {
    let at = text.lines().position(|l| l.starts_with(PROBLEM_MARKER))? + 1;
    let line = text.lines().nth(at)?;
    Some(
        Diagnostic::new(
            Position::new(at as u32, 0)..Position::new(at as u32, line.chars().count() as u32),
            "syntax error: expected a column list before FROM",
        )
        .with_severity(DiagnosticSeverity::Error),
    )
}

/// Waits until fold candidates exist, the only public sign that highlighting landed.
async fn wait_for_highlight(
    state: &Entity<EditorState>,
    started: Instant,
    cx: &mut gpui::AsyncApp,
) {
    let begun = Instant::now();
    loop {
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
        if cx.update(|app| !state.read(app).fold_candidates().is_empty()) {
            metric("highlighted", started);
            return;
        }
        if begun.elapsed() > HIGHLIGHT_TIMEOUT {
            eprintln!("metric: highlighted unknown");
            return;
        }
    }
}

/// Prints the memory line and quits, once the caller says the work has landed.
async fn finish(exit_after: bool, script_done: Rc<Cell<bool>>, cx: &mut gpui::AsyncApp) {
    while !script_done.get() {
        cx.background_executor()
            .timer(Duration::from_millis(20))
            .await;
    }
    if exit_after {
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        eprintln!("{}", rss_line());
        cx.update(|app| app.quit());
    }
}

impl View {
    fn edit(
        text: String,
        steps: harness::keys::Steps,
        args: &Args,
        started: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let wrap = !args.no_wrap;
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("sql")
                .line_number(true)
                .folding(args.folding)
                .soft_wrap(wrap)
                .default_value(text)
        });
        metric("state", started);
        state.update(cx, |s, cx| s.focus(window, cx));

        if let Some(line) = args.blame {
            let provider = blame::FixedLine {
                line: line - 1,
                text: blame::TEXT.into(),
            };
            state.update(cx, |s, _| {
                s.lsp_mut().inlay_hint_provider = Some(Rc::new(provider));
            });
        }

        if args.problem {
            let push = |state: &mut EditorState| {
                let text = state.value();
                if let (Some(d), Some(set)) = (problem(&text), state.diagnostics_mut()) {
                    set.push(d);
                }
            };
            state.update(cx, |s, _| push(s));
            // A change clears the set, so push again after every edit.
            cx.subscribe(&state, move |_, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    state.update(cx, |s, _| push(s));
                }
            })
            .detach();
        }

        let frame = Rc::new(Cell::new(false));
        let script_done = Rc::new(Cell::new(steps.is_empty()));
        if !steps.is_empty() {
            let (state, frame, done) = (state.clone(), frame.clone(), script_done.clone());
            let window = window.window_handle();
            cx.spawn(async move |_, cx| script::run(steps, window, state, frame, done, cx).await)
                .detach();
        }

        let highlighted = state.clone();
        let exit_after = args.exit;
        // Fold candidates are the only sign that highlighting finished, and they exist only with
        // folding.
        let folding = args.folding;
        cx.spawn(async move |_, cx| {
            if folding {
                wait_for_highlight(&highlighted, started, cx).await;
            }
            finish(exit_after, script_done, cx).await;
        })
        .detach();

        Self {
            body: Body::Edit(state),
            readonly: args.readonly,
            started,
            frame,
        }
    }

    /// Builds the patch off the UI thread; the view says "Comparing" until it lands.
    fn diff(
        left: String,
        right: String,
        name: String,
        args: &Args,
        started: Instant,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = cx.background_spawn(async move { compare::compare(&left, &right, &name) });
        let mode = if args.unified {
            DiffMode::Unified
        } else {
            DiffMode::Split
        };
        let blame = args.blame;
        let exit_after = args.exit;
        cx.spawn(async move |this, cx| {
            let compared = task.await.unwrap_or_else(|e| fail(format!("{e:#}")));
            metric("patch", started);
            this.update(cx, |view, cx| {
                view.body = match compared {
                    compare::Compared::Same => Body::Same,
                    compare::Compared::Files(files) => {
                        let annotations = match (blame, files.first()) {
                            (Some(line), Some(file)) => vec![DiffAnnotation::line(
                                "blame",
                                DiffLinePosition::new(
                                    file.path().clone(),
                                    DiffSide::Modified,
                                    line as usize,
                                ),
                            )],
                            _ => vec![],
                        };
                        let state = cx.new(|cx| {
                            DiffState::new(files, cx)
                                .with_mode(mode)
                                .with_context_lines(Some(3))
                        });
                        Body::Diff { state, annotations }
                    }
                };
                cx.notify();
            })
            .ok();
            finish(exit_after, Rc::new(Cell::new(true)), cx).await;
        })
        .detach();
        Self {
            body: Body::Comparing,
            readonly: true,
            started,
            frame: Rc::new(Cell::new(false)),
        }
    }
}

impl Render for View {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.frame.replace(true) {
            metric("first_frame", self.started);
        }
        let tokens = cx.global::<Tokens>();
        let muted = tokens.color("fg-muted");
        let root = div().size_full().bg(tokens.color("bg"));
        match &self.body {
            Body::Edit(state) => {
                // Monaco's lineNumbersMinChars is 5, the library sizes the gutter for 3 digits and
                // adds 6 px of its own padding on the left.
                let advance = tokens.px("t-md") * MONO_ADVANCE;
                let left =
                    (LINE_NUMBER_MIN_CHARS - LIBRARY_GUTTER_DIGITS) * advance - LIBRARY_GUTTER_PAD;
                let text = if hook::enabled() {
                    state.read(cx).value()
                } else {
                    SharedString::default()
                };
                let node = Node {
                    text,
                    color: tokens.color("fg"),
                    background: Some(tokens.color("bg")),
                    font_size: px(tokens.px("t-md")),
                    selected: false,
                    ..Default::default()
                };
                let root = hook::frame(root.relative());
                hook::mark(root, "editor", node).child(
                    Editor::new(state)
                        .bordered(false)
                        .readonly(self.readonly)
                        .gutter_style(GutterStyle::default().with_gap(px(GUTTER_GAP)))
                        .font_features(FontFeatures::disable_ligatures())
                        .pl(px(left))
                        .size_full(),
                )
            }
            Body::Comparing => root.p_4().text_color(muted).child("Comparing"),
            Body::Same => root.p_4().text_color(muted).child("No changes"),
            Body::Diff { state, annotations } => {
                let fg = tokens.color("fg");
                let bar = tokens.color("select-edge");
                root.child(
                    Diff::new(state)
                        .annotations(annotations.clone())
                        .render_annotation(move |_, _, _| {
                            div()
                                .px_3()
                                .py_1()
                                .border_l_2()
                                .border_color(bar)
                                .text_color(fg)
                                .child(blame::TEXT)
                        })
                        .size_full(),
                )
            }
        }
    }
}

fn main() {
    let started = Instant::now();
    let args = Args::parse();
    let path = args.file.clone().unwrap_or_else(|| DEFAULT_FILE.into());
    let text = load(&path, args.repeat_to).unwrap_or_else(|e| fail(format!("{e:#}")));
    metric("read", started);
    if let Some(out) = &args.dump {
        fs::write(out, &text).unwrap_or_else(|e| fail(format!("write {}: {e}", out.display())));
        return;
    }
    if args.bench {
        bench(&text).unwrap_or_else(|e| fail(format!("{e:#}")));
        return;
    }
    let steps = args
        .keys
        .as_deref()
        .map(harness::keys::parse)
        .transpose()
        .unwrap_or_else(|e| fail(format!("{e:#}")))
        .unwrap_or_default();
    if args.diff.is_some() && !steps.is_empty() {
        fail("--keys drives the editor view, not --diff");
    }
    let right = args
        .diff
        .as_ref()
        .map(|p| load(p, args.repeat_to).unwrap_or_else(|e| fail(format!("{e:#}"))));

    harness::run("editor", move |window, cx: &mut App| {
        if let Err(e) = syntax::install(cx) {
            fail(format!("{e:#}"));
        }
        cx.bind_keys([KeyBinding::new("ctrl-shift-z", Redo, Some("Input"))]);
        cx.new(|cx| match right {
            Some(right) => {
                let name = args
                    .diff
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map_or_else(|| "text".into(), |n| n.to_string_lossy().into_owned());
                View::diff(text, right, name, &args, started, cx)
            }
            None => View::edit(text, steps, &args, started, window, cx),
        })
    });
}
