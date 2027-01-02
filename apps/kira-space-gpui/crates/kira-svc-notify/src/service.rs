//! `AgentNotifyService`: windows report what they show, and Settings sends a test note.

use std::sync::Arc;

use kira_service::{Registry, Service, ServiceError};
use kira_wire::bridge::{
    AGENT_NOTIFY_SERVICE_REPORT_FOCUS, AGENT_NOTIFY_SERVICE_SEND_TEST, ReportFocusArgs,
};

use crate::notifier::Notifier;

const MAX_ID_BYTES: usize = 128;

pub struct AgentNotifyService {
    notifier: Arc<Notifier>,
}

impl AgentNotifyService {
    pub fn new(notifier: Arc<Notifier>) -> Arc<Self> {
        Arc::new(Self { notifier })
    }

    fn report_focus(&self, report: ReportFocusArgs) -> Result<(), ServiceError> {
        if report.window_key.is_empty() {
            return Err(ServiceError::required("windowKey"));
        }
        let fields = [
            ("windowKey", &report.window_key),
            ("module", &report.module),
            ("activeTerminalId", &report.active_terminal_id),
            ("adeTaskId", &report.ade_task_id),
            ("activeScriptRunId", &report.active_script_run_id),
        ];
        if let Some((name, _)) = fields.iter().find(|(_, value)| value.len() > MAX_ID_BYTES) {
            return Err(ServiceError::contract(format!(
                "{name} exceeds {MAX_ID_BYTES} bytes"
            )));
        }
        self.notifier.report_focus(report);
        Ok(())
    }
}

impl Service for AgentNotifyService {
    fn name(&self) -> &'static str {
        "agentnotify"
    }

    fn register(self: Arc<Self>, to: &mut Registry) {
        to.method(
            AGENT_NOTIFY_SERVICE_REPORT_FOCUS,
            |service: Arc<Self>, _, (args,)| async move { service.report_focus(args) },
        );
        to.method(
            AGENT_NOTIFY_SERVICE_SEND_TEST,
            |service: Arc<Self>, _, _| async move {
                service.notifier.send_test();
                // The answer says the note was posted.
                service.notifier.notes_sent().await;
                Ok(())
            },
        );
    }
}
