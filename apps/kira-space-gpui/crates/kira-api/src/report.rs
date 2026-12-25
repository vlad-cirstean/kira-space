//! The strips over the tree: what an import or export did, and what failed.

use gpui::{
    AnyElement, AnyWindowHandle, App, IntoElement, ParentElement as _, Styled as _, WeakEntity,
    div, px,
};
use kira_core::actions::{Actions, OpenEnvironments};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::lengths;
use kira_wire::bridge::{ImportFileResult, ImportResult, ImportWarning};

use crate::panel::CollectionsPanel;

/// One imported file: its kind, its summary and what the import left out.
struct Line {
    kind: &'static str,
    text: String,
    warnings: Vec<ImportWarning>,
}

fn line(file: &ImportFileResult, cx: &App) -> Line {
    let count = |message, count: i64| t(cx, message, &[("count", count.into())]);
    if let Some(report) = &file.collection {
        let text = t(
            cx,
            studio::API_IMPORT_REPORT_SUMMARY_DESCRIPTION,
            &[
                ("name", report.name.clone().into()),
                (
                    "requests",
                    count(studio::API_IMPORT_REPORT_REQUESTS_LABEL, report.requests).into(),
                ),
                (
                    "folders",
                    count(studio::API_IMPORT_REPORT_FOLDERS_LABEL, report.folders).into(),
                ),
            ],
        );
        return Line {
            kind: "collection",
            text,
            warnings: report.warnings.clone(),
        };
    }
    if let Some(report) = &file.environment {
        let variables = count(common::FIELD_VARIABLE_COUNT_LABEL, report.variables);
        let text = t(
            cx,
            studio::API_IMPORT_REPORT_ENVIRONMENT_DESCRIPTION,
            &[
                ("name", report.name.clone().into()),
                ("variables", variables.into()),
            ],
        );
        return Line {
            kind: "environment",
            text,
            warnings: report.warnings.clone(),
        };
    }
    let text = t(
        cx,
        studio::API_IMPORT_REPORT_FAILED_ERROR,
        &[
            ("file", file.file_name.clone().into()),
            ("detail", file.error.clone().unwrap_or_default().into()),
        ],
    );
    Line {
        kind: "failed",
        text,
        warnings: Vec::new(),
    }
}

/// A strip with its close button.
fn strip(
    testid: &'static str,
    variant: AlertVariant,
    body: impl IntoElement,
    dismiss: Option<(&'static str, String, Dismiss, WeakEntity<CollectionsPanel>)>,
) -> AnyElement {
    let mut row = div()
        .flex()
        .w_full()
        .items_start()
        .gap(px(lengths::S_2))
        .child(div().flex().flex_col().flex_1().min_w_0().child(body));
    if let Some((id, label, run, panel)) = dismiss {
        row = row.child(
            action_button(id)
                .icon("close")
                .label(label)
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::KiraIcon)
                .on_press(move |_, cx| {
                    panel
                        .update(cx, |panel, cx| {
                            run(panel);
                            cx.notify();
                        })
                        .ok();
                }),
        );
    }
    mark(testid, alert(variant).strip(true).child(row)).into_any_element()
}

type Dismiss = fn(&mut CollectionsPanel);

fn import_report(
    result: &ImportResult,
    panel: &WeakEntity<CollectionsPanel>,
    window: AnyWindowHandle,
    cx: &App,
) -> AnyElement {
    let lines: Vec<Line> = result.files.iter().map(|f| line(f, cx)).collect();
    let tone = if lines.iter().any(|l| l.kind == "failed") {
        AlertVariant::Error
    } else if lines.iter().any(|l| !l.warnings.is_empty()) {
        AlertVariant::Warn
    } else {
        AlertVariant::Info
    };
    let unset: Vec<String> = result
        .files
        .iter()
        .flat_map(|f| {
            f.collection
                .as_ref()
                .map(|r| &r.secrets_unset)
                .or_else(|| f.environment.as_ref().map(|r| &r.secrets_unset))
        })
        .flatten()
        .cloned()
        .collect();
    let mut body = div().flex().flex_col().gap(px(lengths::S_1));
    for line in lines {
        let mut file = div()
            .flex()
            .flex_col()
            .child(mark("import-report-summary", div().child(text(line.text))));
        for warning in line.warnings {
            let detail = div().pl(px(lengths::S_2)).child(text(warning.detail));
            file = file.child(mark("import-report-warning", detail).data("kind", warning.kind));
        }
        body = body.child(mark("import-report-file", file).data("kind", line.kind));
    }
    if !unset.is_empty() {
        let note = t(
            cx,
            studio::API_IMPORT_REPORT_SECRETS_UNSET_DESCRIPTION,
            &[
                ("count", unset.len().into()),
                ("names", unset.join(", ").into()),
            ],
        );
        body = body.child(mark(
            "import-report-secrets",
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .child(div().flex_1().min_w_0().child(text(note)))
                .child(
                    action_button("import-report-open-variables")
                        .icon("variable-group")
                        .label(t(cx, studio::API_IMPORT_REPORT_OPEN_VARIABLES_LABEL, &[]))
                        .on_press(move |_, cx| {
                            let open = OpenEnvironments {
                                collection_id: None,
                            };
                            Actions::run(open, window, cx);
                        }),
                ),
        ));
    }
    strip(
        "import-report",
        tone,
        body,
        Some((
            "import-report-dismiss",
            t(cx, common::ACTION_DISMISS_LABEL, &[]),
            |panel| panel.report = None,
            panel.clone(),
        )),
    )
}

/// The strips that have something to say.
pub(crate) fn strips(
    panel: &CollectionsPanel,
    weak: &WeakEntity<CollectionsPanel>,
    window: AnyWindowHandle,
    load_error: Option<String>,
    cx: &App,
) -> Vec<AnyElement> {
    let dismiss = |id: &'static str, run: Dismiss| {
        let label = t(cx, common::ACTION_DISMISS_LABEL, &[]);
        Some((id, label, run, weak.clone()))
    };
    let mut out = Vec::new();
    if let Some(result) = &panel.report {
        out.push(import_report(result, weak, window, cx));
    }
    if let Some(warning) = &panel.export_warning {
        out.push(strip(
            "export-warning",
            AlertVariant::Warn,
            div().child(text(warning.clone())),
            dismiss("export-warning-dismiss", |panel| {
                panel.export_warning = None
            }),
        ));
    }
    if let Some(error) = &panel.error {
        out.push(strip(
            "collections-error",
            AlertVariant::Error,
            div().child(text(error.clone())),
            dismiss("collections-error-dismiss", |panel| panel.error = None),
        ));
    }
    if let Some(error) = load_error {
        out.push(strip(
            "collections-tree-load-error",
            AlertVariant::Error,
            div().child(text(error)),
            None,
        ));
    }
    out
}
