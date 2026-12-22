//! Can `gpui-component`'s editor stand in for Monaco? One window, one text, flags for each case.

mod syntax;

use std::{
    fs,
    path::PathBuf,
    process::exit,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, KeyBinding, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gpui_component::{
    highlighter::{Diagnostic, DiagnosticSeverity},
    input::{Editor, EditorState, InputEvent, Position, Redo},
};
use harness::Tokens;

const DEFAULT_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/orders.sql");
const USAGE: &str = "usage: editor [--file P] [--repeat-to MB] [--problem] [--readonly] \
[--no-wrap] [--bench] [--dump P] [--exit]";
const PROBLEM_MARKER: &str = "-- broken";
const HIGHLIGHT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Args {
    file: Option<PathBuf>,
    repeat_to: Option<usize>,
    problem: bool,
    readonly: bool,
    no_wrap: bool,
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

struct View {
    state: Entity<EditorState>,
    readonly: bool,
    started: Instant,
    frame_seen: bool,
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

impl View {
    fn new(
        text: String,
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
                .folding(true)
                .soft_wrap(wrap)
                .default_value(text)
        });
        metric("state", started);
        state.update(cx, |s, cx| s.focus(window, cx));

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

        let highlighted = state.clone();
        let exit_after = args.exit;
        cx.spawn(async move |_, cx| {
            let begun = Instant::now();
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(20))
                    .await;
                if cx.update(|app| !highlighted.read(app).fold_candidates().is_empty()) {
                    metric("highlighted", started);
                    break;
                }
                if begun.elapsed() > HIGHLIGHT_TIMEOUT {
                    eprintln!("metric: highlighted unknown");
                    break;
                }
            }
            if exit_after {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                eprintln!("{}", rss_line());
                cx.update(|app| app.quit());
            }
        })
        .detach();

        Self {
            state,
            readonly: args.readonly,
            started,
            frame_seen: false,
        }
    }
}

impl Render for View {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.frame_seen {
            self.frame_seen = true;
            metric("first_frame", self.started);
        }
        div()
            .size_full()
            .bg(cx.global::<Tokens>().color("bg"))
            .child(
                Editor::new(&self.state)
                    .bordered(false)
                    .readonly(self.readonly)
                    .size_full(),
            )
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

    harness::run("editor", move |window, cx: &mut App| {
        if let Err(e) = syntax::install(cx) {
            fail(format!("{e:#}"));
        }
        cx.bind_keys([KeyBinding::new("ctrl-shift-z", Redo, Some("Input"))]);
        cx.new(|cx| View::new(text, &args, started, window, cx))
    });
}
