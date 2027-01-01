//! Rename, limits with the restart policy, then networks. Each step is valid alone, so nothing is
//! rolled back; the first failure ends the run.

use std::collections::BTreeSet;

use kira_wire::docker::{EditNetwork, EditSpec, InPlaceSpec, Resources, UpdateArgs, UpdateResult};
use serde_json::{Map, Value, json};

use super::{Calls, claim, load, step_error, validate_in_place};
use crate::actions::{ACTION_TIMEOUT, Claims};
use crate::engine::{Client, EngineError, Env, escape};

/// The update body of the changed fields only: the engine reads zero as "unchanged".
pub fn resource_delta(current: &Resources, wanted: &Resources) -> Map<String, Value> {
    let (c, w) = (current, wanted);
    let mut delta = Map::new();
    let mut set = |key: &str, differs: bool, value: Value| {
        if differs {
            delta.insert(key.to_owned(), value);
        }
    };
    set(
        "CpuShares",
        w.cpu_shares != c.cpu_shares,
        json!(w.cpu_shares),
    );
    set("NanoCpus", w.nano_cpus != c.nano_cpus, json!(w.nano_cpus));
    set("CpuQuota", w.cpu_quota != c.cpu_quota, json!(w.cpu_quota));
    set(
        "CpuPeriod",
        w.cpu_period != c.cpu_period,
        json!(w.cpu_period),
    );
    set(
        "CpusetCpus",
        w.cpuset_cpus != c.cpuset_cpus,
        json!(w.cpuset_cpus),
    );
    set(
        "CpusetMems",
        w.cpuset_mems != c.cpuset_mems,
        json!(w.cpuset_mems),
    );
    set(
        "MemoryReservation",
        w.memory_reservation != c.memory_reservation,
        json!(w.memory_reservation),
    );
    set(
        "BlkioWeight",
        w.blkio_weight != c.blkio_weight,
        json!(w.blkio_weight),
    );
    // The engine checks the two against each other.
    let memory = w.memory != c.memory || w.memory_swap != c.memory_swap;
    set("Memory", memory && w.memory != c.memory, json!(w.memory));
    set(
        "MemorySwap",
        memory && w.memory_swap != 0,
        json!(w.memory_swap),
    );
    let pids = if w.pids_limit == 0 { -1 } else { w.pids_limit };
    set("PidsLimit", w.pids_limit != c.pids_limit, json!(pids));
    delta
}

struct Run<'a> {
    calls: Calls<'a>,
    env: &'a Env,
    id: String,
    current: EditSpec,
    wanted: InPlaceSpec,
    /// The endpoints as inspected, by network.
    endpoints: Value,
    result: UpdateResult,
    /// Set when a failed alias change tried to attach the old endpoint again.
    restored: Option<bool>,
}

impl Run<'_> {
    fn failed(&self, step: &str, error: EngineError) -> kira_service::ServiceError {
        let mut details = Map::new();
        details.insert("applied".into(), json!(self.result.applied));
        if let Some(restored) = self.restored {
            details.insert("restored".into(), json!(restored));
        }
        step_error(self.calls, self.env, step, error, details)
    }

    async fn rename(&mut self) -> Result<(), EngineError> {
        if self.wanted.name == self.current.in_place.name {
            return Ok(());
        }
        let path = format!(
            "/containers/{}/rename?name={}",
            self.id,
            escape(&self.wanted.name, false)?
        );
        match self.calls.post(&path, None).await {
            Ok(_) => {
                self.result.applied.push("rename".into());
                Ok(())
            }
            Err(error) => Err(self.failed("rename", error).into()),
        }
    }

    async fn limits(&mut self) -> Result<(), EngineError> {
        let mut body = resource_delta(&self.current.in_place.resources, &self.wanted.resources);
        let resources = !body.is_empty();
        let restart = self.wanted.restart != self.current.in_place.restart;
        if !resources && !restart {
            return Ok(());
        }
        if restart {
            body.insert(
                "RestartPolicy".into(),
                json!({
                    "Name": self.wanted.restart.name,
                    "MaximumRetryCount": self.wanted.restart.max_retries,
                }),
            );
        }
        let path = format!("/containers/{}/update", self.id);
        let answer = match self.calls.post(&path, Some(&body.into())).await {
            Ok(answer) => answer,
            Err(error) => {
                let step = if resources { "resources" } else { "restart" };
                return Err(self.failed(step, error).into());
            }
        };
        let warnings = answer.get("Warnings").and_then(Value::as_array);
        let warnings = warnings.into_iter().flatten().filter_map(Value::as_str);
        self.result.warnings.extend(warnings.map(str::to_owned));
        for (changed, step) in [(resources, "resources"), (restart, "restart")] {
            if changed {
                self.result.applied.push(step.into());
            }
        }
        Ok(())
    }

    async fn networks(&mut self) -> Result<(), EngineError> {
        let current = self.current.in_place.networks.clone();
        let wanted = self.wanted.networks.clone();
        let names: BTreeSet<&str> = current
            .iter()
            .chain(&wanted)
            .map(|network| network.name.as_str())
            .collect();
        for name in names {
            let find = |list: &[EditNetwork]| list.iter().find(|n| n.name == name).cloned();
            let (had, want) = (find(&current), find(&wanted));
            match self.network(name, had, want).await {
                Ok(true) => self.result.applied.push(format!("network:{name}")),
                Ok(false) => {}
                Err(error) => {
                    return Err(self.failed(&format!("network:{name}"), error).into());
                }
            }
        }
        Ok(())
    }

    async fn connect(
        &self,
        calls: Calls<'_>,
        name: &str,
        aliases: &[String],
        keep: bool,
    ) -> Result<(), EngineError> {
        let mut endpoint = Map::new();
        endpoint.insert("Aliases".into(), json!(aliases));
        // A static address and driver options stay across a re-attach.
        if keep && let Some(old) = self.endpoints.get(name) {
            for key in ["IPAMConfig", "DriverOpts"] {
                if let Some(value) = old.get(key).filter(|value| !value.is_null()) {
                    endpoint.insert(key.into(), value.clone());
                }
            }
        }
        let path = format!("/networks/{}/connect", escape(name, false)?);
        let body = json!({ "Container": self.id, "EndpointConfig": endpoint });
        calls.post(&path, Some(&body)).await.map(drop)
    }

    /// Detaches, attaches, or both: the engine cannot update an endpoint, so an alias change is a
    /// re-attach.
    async fn network(
        &mut self,
        name: &str,
        had: Option<EditNetwork>,
        want: Option<EditNetwork>,
    ) -> Result<bool, EngineError> {
        if let (Some(had), Some(want)) = (&had, &want)
            && had.aliases == want.aliases
        {
            return Ok(false);
        }
        if had.is_some() {
            let path = format!("/networks/{}/disconnect", escape(name, false)?);
            let body = json!({ "Container": self.id });
            self.calls.post(&path, Some(&body)).await?;
        }
        let Some(want) = want else {
            return Ok(true);
        };
        let attached = self
            .connect(self.calls, name, &want.aliases, had.is_some())
            .await;
        if let Err(error) = attached {
            if let Some(had) = had {
                // On a fresh limit, so that a timed-out edit still restores.
                let fresh = Calls::within(self.calls.client, ACTION_TIMEOUT);
                let again = self.connect(fresh, name, &had.aliases, true).await;
                self.restored = Some(again.is_ok());
            }
            return Err(error);
        }
        Ok(true)
    }
}

pub async fn update(
    client: &Client,
    env: &Env,
    claims: &Claims,
    args: UpdateArgs,
) -> Result<UpdateResult, EngineError> {
    let _claim = claim(claims, &args.id)?;
    let calls = Calls::within(client, ACTION_TIMEOUT);
    let (raw, current) = load(calls, &args.id, &args.base_hash).await?;
    validate_in_place(&current, &args.spec)?;
    let endpoints = raw
        .get("NetworkSettings")
        .and_then(|settings| settings.get("Networks"))
        .cloned()
        .unwrap_or_default();
    let mut run = Run {
        calls,
        env,
        id: escape(&current.id, false)?,
        current,
        wanted: args.spec,
        endpoints,
        result: UpdateResult::default(),
        restored: None,
    };
    run.rename().await?;
    run.limits().await?;
    run.networks().await?;
    Ok(run.result)
}
