//! Replaces a container: create beside it, connect, stop the old, swap the names, start, remove.
//! A failed step puts the old one back.

use std::time::Duration;

use hyper::Method;
use kira_base::ids::Prefix;
use kira_messages::text::backend::CoreDockerEditImageMissingBody;
use kira_service::{ServiceError, codes};
use kira_wire::docker::{RecreateArgs, RecreateResult};
use serde_json::{Map, Value, json};

use super::build::{Built, ImageDefaults, build};
use super::{Calls, claim, load, step_error, validate_recreate};
use crate::actions::{ACTION_TIMEOUT, Claims};
use crate::engine::{Client, EngineError, Env, escape};

const TIMEOUT: Duration = Duration::from_secs(180);

struct Swap<'a> {
    env: &'a Env,
    old_id: String,
    old_name: String,
    old_temp: String,
    new_id: String,
    new_temp: String,
    was_running: bool,
    old_renamed: bool,
}

type Failure = (String, EngineError);

impl Swap<'_> {
    async fn run(&mut self, calls: Calls<'_>, built: &Built, name: &str) -> Result<(), Failure> {
        let at = |step: &str| {
            let step = step.to_owned();
            move |error| (step, error)
        };
        for (network, endpoint) in &built.extra {
            let step = format!("network:{network}");
            let path = format!(
                "/networks/{}/connect",
                escape(network, false).map_err(at(&step))?
            );
            let body = json!({ "Container": self.new_id, "EndpointConfig": endpoint });
            calls.post(&path, Some(&body)).await.map_err(at(&step))?;
        }
        let old = format!("/containers/{}", self.old_id);
        let new = format!("/containers/{}", self.new_id);
        if self.was_running {
            let path = format!("{old}/stop");
            calls.post(&path, None).await.map_err(at("stop"))?;
        }
        let path = format!("{old}/rename?name={}", self.old_temp);
        calls.post(&path, None).await.map_err(at("rename-old"))?;
        self.old_renamed = true;
        let path = format!("{new}/rename?name={name}");
        calls.post(&path, None).await.map_err(at("rename-new"))?;
        if self.was_running {
            let path = format!("{new}/start");
            calls.post(&path, None).await.map_err(at("start"))?;
        }
        Ok(())
    }

    /// Removes the new container, restores the old name and starts it, on a fresh limit so that a
    /// timed-out recreate still restores.
    async fn roll_back(&self, client: &Client, (step, cause): Failure) -> ServiceError {
        let calls = Calls::within(client, ACTION_TIMEOUT);
        let mut left = Vec::new();
        let mut old_now = &self.old_name;
        if self.old_renamed {
            old_now = &self.old_temp;
        }
        let path = format!("/containers/{}?force=true", self.new_id);
        match calls.call(Method::DELETE, &path, None).await {
            Err(error) if !error.is_not_found() => {
                left.push(json!({ "id": self.new_id, "name": self.new_temp }));
            }
            _ => {}
        }
        let old = format!("/containers/{}", self.old_id);
        if self.old_renamed {
            let path = format!("{old}/rename?name={}", self.old_name);
            if calls.post(&path, None).await.is_ok() {
                old_now = &self.old_name;
            } else {
                left.push(json!({ "id": self.old_id, "name": old_now }));
            }
        }
        if self.was_running && calls.post(&format!("{old}/start"), None).await.is_err() {
            left.push(json!({ "id": self.old_id, "name": old_now }));
        }
        let mut details = Map::new();
        details.insert("restored".into(), json!(left.is_empty()));
        if !left.is_empty() {
            details.insert("containers".into(), Value::Array(left));
        }
        let mut error = step_error(calls, self.env, &step, cause, details);
        codes::RECREATE_FAILED.clone_into(&mut error.code);
        error
    }
}

/// `Config` of an image, `None` when it cannot be read.
async fn image_config(calls: Calls<'_>, image: &str) -> Result<Value, EngineError> {
    let path = format!("/images/{}/json", escape(image, true)?);
    let mut inspect = calls.get(&path).await?;
    Ok(inspect
        .get_mut("Config")
        .map(Value::take)
        .unwrap_or_default())
}

fn temp_name(name: &str, tag: &str) -> Result<String, EngineError> {
    let id = Prefix::DockerTemp.mint().map_err(ServiceError::from)?;
    Ok(format!("{name}-kira-{tag}-{id}"))
}

/// The caller runs this where a lost caller does not end it half way.
pub async fn recreate(
    client: &Client,
    env: &Env,
    claims: &Claims,
    args: RecreateArgs,
) -> Result<RecreateResult, EngineError> {
    let _claim = claim(claims, &args.id)?;
    let calls = Calls::within(client, TIMEOUT);
    let (raw, current) = load(calls, &args.id, &args.base_hash).await?;
    validate_recreate(&current, &args.in_place, &args.recreate)?;

    let image = &args.recreate.image;
    image_config(calls, image).await.map_err(|error| {
        if error.is_not_found() {
            let text = CoreDockerEditImageMissingBody { image };
            return ServiceError::text(codes::NOT_FOUND, text).into();
        }
        error
    })?;
    let mut old = None;
    if *image != current.recreate.image
        && let Some(id) = raw.get("Image").and_then(Value::as_str)
    {
        old = image_config(calls, id).await.ok().map(ImageDefaults);
    }
    let built = build(&raw, old.as_ref(), &args.in_place, &args.recreate);

    let name = &current.in_place.name;
    let running = raw.pointer("/State/Running").and_then(Value::as_bool);
    let mut swap = Swap {
        env,
        old_id: escape(&current.id, false)?,
        old_name: name.clone(),
        old_temp: temp_name(name, "old")?,
        new_id: String::new(),
        new_temp: temp_name(name, "new")?,
        was_running: running == Some(true),
        old_renamed: false,
    };
    let path = format!("/containers/create?name={}", swap.new_temp);
    let created = match calls.post(&path, Some(&built.body)).await {
        Ok(created) => created,
        Err(error) => return Err(step_error(calls, env, "create", error, Map::new()).into()),
    };
    let new_id = created
        .get("Id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    swap.new_id = escape(new_id, false)?;
    let mut warnings: Vec<String> = created
        .get("Warnings")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    if let Err(failure) = swap.run(calls, &built, &args.in_place.name).await {
        return Err(swap.roll_back(client, failure).await.into());
    }
    let remove = Calls::within(client, ACTION_TIMEOUT);
    let path = format!("/containers/{}", swap.old_id);
    if let Err(error) = remove.call(Method::DELETE, &path, None).await {
        warnings.push(format!("old container kept as {}: {error}", swap.old_temp));
    }
    Ok(RecreateResult {
        id: swap.new_id,
        name: args.in_place.name,
        old_id: current.id,
        warnings,
    })
}
