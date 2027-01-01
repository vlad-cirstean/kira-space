//! The complete rule set of a script, in the order a user sees the first broken one.

use std::path::Path;

use kira_base::palette;
use kira_messages::messages::catalog::backend as catalog;
use kira_messages::text::backend as texts;
use kira_svc_agents::provider::Catalog;
use kira_wire::scripts::Schedule;

use crate::model::{
    DIR_MODE_FIXED, DIR_MODE_KIRA, Fields, KIND_SCRIPT, KIND_SMART, MAX_COLLECTION_RUNES, NO_COLOR,
    ScriptError,
};
use crate::{cron, env_binding, mcp, params, smart};

/// The schedule timeout of a normal script without one.
pub const DEFAULT_SCHEDULE_TIMEOUT: &str = mcp::DEFAULT_TIMEOUT;

/// Checks `fields` for a create and for the file rule. It trims and fills defaults in place.
pub fn validate(fields: &mut Fields, models: &Catalog) -> Result<(), ScriptError> {
    for text in [
        &mut fields.name,
        &mut fields.command,
        &mut fields.collection,
    ] {
        *text = text.trim().to_owned();
    }
    if fields.name.is_empty() {
        return Err(ScriptError::new(
            "/name",
            catalog::CORE_RUNS_NAME_REQUIRED_BODY,
        ));
    }
    if fields.collection.chars().count() > MAX_COLLECTION_RUNES {
        let text = texts::CoreRunsCollectionLongBody {
            max: &MAX_COLLECTION_RUNES,
        }
        .to_string();
        return Err(ScriptError::filled(
            "/collection",
            catalog::CORE_RUNS_COLLECTION_LONG_BODY,
            text,
        ));
    }
    check_kind(fields, models)?;
    params::check(&mut fields.params, &fields.kind, &fields.command)?;
    if let Some(schedule) = &mut fields.schedule {
        check_schedule(schedule, &fields.kind, &fields.params)?;
    }
    if let Some(access) = &mut fields.mcp {
        mcp::check(access, &fields.kind)?;
    }
    check_place(fields)?;
    if fields.color.is_empty() {
        NO_COLOR.clone_into(&mut fields.color);
    }
    if !palette::valid(&fields.color) {
        return Err(ScriptError::new(
            "/color",
            catalog::CORE_RUNS_COLOR_INVALID_BODY,
        ));
    }
    Ok(())
}

fn check_kind(fields: &mut Fields, models: &Catalog) -> Result<(), ScriptError> {
    if fields.kind.is_empty() {
        KIND_SCRIPT.clone_into(&mut fields.kind);
    }
    match fields.kind.as_str() {
        KIND_SCRIPT => {
            if fields.smart.is_some() {
                return Err(ScriptError::new(
                    "/smart",
                    catalog::CORE_RUNS_SCRIPT_NO_SMART_BODY,
                ));
            }
            if fields.command.is_empty() {
                return Err(ScriptError::new(
                    "/command",
                    catalog::CORE_RUNS_COMMAND_REQUIRED_BODY,
                ));
            }
        }
        KIND_SMART => {
            if fields.command.is_empty() {
                return Err(ScriptError::new(
                    "/prompt",
                    catalog::CORE_RUNS_PROMPT_REQUIRED_BODY,
                ));
            }
            if fields.command.chars().count() > smart::MAX_PROMPT {
                let text = texts::CoreScriptRunPromptTooLongBody {
                    max: &smart::MAX_PROMPT,
                }
                .to_string();
                return Err(ScriptError::filled(
                    "/prompt",
                    catalog::CORE_SCRIPT_RUN_PROMPT_TOO_LONG_BODY,
                    text,
                ));
            }
            smart::check(fields.smart.get_or_insert_default(), models)?;
        }
        _ => {
            return Err(ScriptError::new(
                "/kind",
                catalog::CORE_RUNS_KIND_INVALID_BODY,
            ));
        }
    }
    Ok(())
}

/// Where a run executes and which environment it reads.
fn check_place(fields: &mut Fields) -> Result<(), ScriptError> {
    if fields.dir_mode.is_empty() {
        DIR_MODE_KIRA.clone_into(&mut fields.dir_mode);
    }
    match fields.dir_mode.as_str() {
        DIR_MODE_KIRA => {
            if !fields.working_dir.is_empty() {
                return Err(ScriptError::new(
                    "/path",
                    catalog::CORE_RUNS_DIR_KIRA_PATH_BODY,
                ));
            }
        }
        DIR_MODE_FIXED => {
            if !Path::new(&fields.working_dir).is_absolute() {
                return Err(ScriptError::new(
                    "/path",
                    catalog::CORE_RUNS_DIR_FIXED_PATH_BODY,
                ));
            }
        }
        _ => {
            return Err(ScriptError::new(
                "/dir",
                catalog::CORE_RUNS_DIR_INVALID_BODY,
            ));
        }
    }
    if fields.environment.is_empty() {
        env_binding::OFF.clone_into(&mut fields.environment);
    }
    if !env_binding::valid(&fields.environment) {
        return Err(ScriptError::new(
            "/environment",
            catalog::CORE_RUNS_ENVIRONMENT_INVALID_BODY,
        ));
    }
    Ok(())
}

fn check_schedule(
    schedule: &mut Schedule,
    kind: &str,
    params: &[kira_wire::scripts::Param],
) -> Result<(), ScriptError> {
    schedule.cron = schedule.cron.trim().to_owned();
    cron::check(&schedule.cron)?;
    if schedule.timezone.is_empty() {
        "UTC".clone_into(&mut schedule.timezone);
    }
    cron::check_zone(&schedule.timezone)?;
    if kind == KIND_SMART {
        if !schedule.timeout.is_empty() {
            return Err(ScriptError::new(
                "/schedule/timeout",
                catalog::CORE_RUNS_SCHEDULE_SMART_TIMEOUT_BODY,
            ));
        }
    } else {
        if schedule.timeout.is_empty() {
            DEFAULT_SCHEDULE_TIMEOUT.clone_into(&mut schedule.timeout);
        }
        if mcp::run_duration(&schedule.timeout).is_none() {
            return Err(ScriptError::new(
                "/schedule/timeout",
                catalog::CORE_RUNS_SCHEDULE_TIMEOUT_BODY,
            ));
        }
    }
    let secret = schedule
        .params
        .keys()
        .find(|name| params.iter().any(|p| p.secret && &p.name == *name));
    if let Some(name) = secret {
        let text = texts::CoreRunsScheduleParamSecretBody { name }.to_string();
        return Err(ScriptError::filled(
            "/schedule/params",
            catalog::CORE_RUNS_SCHEDULE_PARAM_SECRET_BODY,
            text,
        ));
    }
    if params::values(params, &schedule.params).is_err() {
        return Err(ScriptError::new(
            "/schedule/params",
            catalog::CORE_RUNS_SCHEDULE_PARAMS_BODY,
        ));
    }
    if schedule.task_id.is_empty() {
        schedule.branch_id.clear();
    }
    Ok(())
}
