//! Mobile access: server status, paired phones and the pairing request waiting for an answer.
//! Writes answer with the new status and the status channel pushes it too, so the views' writes
//! need no local copy.

use gpui::{App, Context};
use kira_query::hydrate::{Held as _, HeldList as _};
use kira_query::hydrate::{Hydrated, hydrate};
use kira_wire::bridge::{
    MOBILE_ACCESS_SERVICE_DEVICES, MOBILE_ACCESS_SERVICE_PENDING_PAIRING,
    MOBILE_ACCESS_SERVICE_STATUS, MobilePairingRequest, MobilePairingSnapshot, MobileStatus,
};
use kira_wire::channels::{MOBILE_DEVICES, MOBILE_PAIRING, MOBILE_STATUS};
use kira_wire::model::MobileDevice;

pub const DEFAULT_PORT: i64 = 7790;

/// Shown before the first snapshot.
pub fn default_status() -> MobileStatus {
    MobileStatus {
        port: DEFAULT_PORT,
        ..MobileStatus::default()
    }
}

/// The pane and the pairing prompt share this. The pending request exists in the backend at
/// boot; following only renders it.
#[derive(Default)]
pub struct MobileAccess {
    status: Option<Hydrated<MobileStatus>>,
    devices: Option<Hydrated<Vec<MobileDevice>>>,
    pairing: Option<Hydrated<MobilePairingSnapshot>>,
}

impl MobileAccess {
    pub fn follow(&mut self, cx: &mut Context<Self>) {
        self.status = Some(hydrate(MOBILE_STATUS, MOBILE_ACCESS_SERVICE_STATUS, [], cx));
        self.devices = Some(hydrate(
            MOBILE_DEVICES,
            MOBILE_ACCESS_SERVICE_DEVICES,
            [],
            cx,
        ));
        self.pairing = Some(hydrate(
            MOBILE_PAIRING,
            MOBILE_ACCESS_SERVICE_PENDING_PAIRING,
            [],
            cx,
        ));
        if let (Some(status), Some(devices), Some(pairing)) =
            (&self.status, &self.devices, &self.pairing)
        {
            status.observe(cx).detach();
            devices.observe(cx).detach();
            pairing.observe(cx).detach();
        }
    }

    pub fn status(&self, cx: &App) -> MobileStatus {
        self.status
            .value(cx)
            .cloned()
            .unwrap_or_else(default_status)
    }

    pub fn devices<'a>(&'a self, cx: &'a App) -> &'a [MobileDevice] {
        self.devices.items(cx)
    }

    pub fn pending<'a>(&'a self, cx: &'a App) -> Option<&'a MobilePairingRequest> {
        self.pairing.value(cx).and_then(|p| p.pending.as_ref())
    }

    /// Requests queued behind the pending one.
    pub fn queued(&self, cx: &App) -> i64 {
        self.pairing.value(cx).map_or(0, |p| p.queued)
    }
}
