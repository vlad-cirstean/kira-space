//! A run's parameters: their rules and the values a run dialog gives them.

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;

use kira_base::script_vars::{self, BUILTIN_VARS};
use kira_messages::messages::catalog::backend as catalog;
use kira_messages::text::backend as texts;
use kira_wire::scripts::Param;
use regex::Regex;

use crate::model::{KIND_SMART, ScriptError};

pub const TEXT: &str = "text";
pub const SELECT: &str = "select";
pub const MULTISELECT: &str = "multiselect";

pub const MAX_PARAMS: usize = 20;
pub const MAX_OPTIONS: usize = 50;
pub const MAX_OPTION_RUNES: usize = 200;
pub const MAX_TEXT_VALUE: usize = 2000;

static NAME: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new("^[a-z][a-z0-9_]{0,31}$").ok());

fn valid_name(name: &str) -> bool {
    NAME.as_ref().is_some_and(|re| re.is_match(name))
}

/// Checks and trims a script's parameters; `prompt` is the command of a smart one.
pub(crate) fn check(params: &mut [Param], kind: &str, prompt: &str) -> Result<(), ScriptError> {
    if params.len() > MAX_PARAMS {
        let text = texts::CoreRunsParamsMaxBody { max: &MAX_PARAMS }.to_string();
        return Err(ScriptError::filled(
            "/params",
            catalog::CORE_RUNS_PARAMS_MAX_BODY,
            text,
        ));
    }
    let mut seen = HashSet::new();
    for (i, param) in params.iter_mut().enumerate() {
        let at = format!("/params/{i}");
        param.name = param.name.trim().to_owned();
        let name_at = format!("{at}/name");
        if !valid_name(&param.name) {
            return Err(ScriptError::new(
                name_at,
                catalog::CORE_RUNS_PARAM_NAME_BODY,
            ));
        }
        if BUILTIN_VARS.contains(&param.name.as_str()) {
            return Err(ScriptError::new(
                name_at,
                catalog::CORE_RUNS_PARAM_RESERVED_BODY,
            ));
        }
        if !seen.insert(param.name.clone()) {
            return Err(ScriptError::new(
                name_at,
                catalog::CORE_RUNS_PARAM_DUPLICATE_BODY,
            ));
        }
        check_shape(param, &at)?;
        if param.secret
            && kind == KIND_SMART
            && script_vars::vars_used(prompt).contains(&param.name.as_str())
        {
            return Err(ScriptError::new(
                "/prompt",
                catalog::CORE_RUNS_PARAM_SECRET_IN_PROMPT_BODY,
            ));
        }
    }
    Ok(())
}

fn check_shape(param: &mut Param, at: &str) -> Result<(), ScriptError> {
    match param.r#type.as_str() {
        TEXT => check_text_param(param, at),
        SELECT | MULTISELECT => check_choice_param(param, at),
        _ => Err(ScriptError::new(
            format!("{at}/type"),
            catalog::CORE_RUNS_PARAM_TYPE_BODY,
        )),
    }
}

fn check_text_param(param: &Param, at: &str) -> Result<(), ScriptError> {
    if !param.options.is_empty() {
        return Err(ScriptError::new(
            format!("{at}/options"),
            catalog::CORE_RUNS_PARAM_TEXT_OPTIONS_BODY,
        ));
    }
    let at = format!("{at}/default");
    match param.default.as_slice() {
        [] => Ok(()),
        [_] if param.secret => Err(ScriptError::new(
            at,
            catalog::CORE_RUNS_PARAM_SECRET_DEFAULT_BODY,
        )),
        [value] => check_value(value, &at),
        _ => Err(ScriptError::new(
            at,
            catalog::CORE_RUNS_PARAM_TEXT_DEFAULT_BODY,
        )),
    }
}

fn check_choice_param(param: &mut Param, at: &str) -> Result<(), ScriptError> {
    if param.secret {
        return Err(ScriptError::new(
            format!("{at}/secret"),
            catalog::CORE_RUNS_PARAM_CHOICE_SECRET_BODY,
        ));
    }
    if param.options.is_empty() || param.options.len() > MAX_OPTIONS {
        let text = texts::CoreRunsParamOptionsCountBody { max: &MAX_OPTIONS }.to_string();
        return Err(ScriptError::filled(
            format!("{at}/options"),
            catalog::CORE_RUNS_PARAM_OPTIONS_COUNT_BODY,
            text,
        ));
    }
    let mut seen = HashSet::new();
    for (i, option) in param.options.iter_mut().enumerate() {
        *option = option.trim().to_owned();
        let at = format!("{at}/options/{i}");
        if option.is_empty()
            || option.chars().count() > MAX_OPTION_RUNES
            || option.contains(['\r', '\n'])
        {
            let text = texts::CoreRunsParamOptionInvalidBody {
                max: &MAX_OPTION_RUNES,
            }
            .to_string();
            return Err(ScriptError::filled(
                at,
                catalog::CORE_RUNS_PARAM_OPTION_INVALID_BODY,
                text,
            ));
        }
        if !seen.insert(option.clone()) {
            return Err(ScriptError::new(
                at,
                catalog::CORE_RUNS_PARAM_OPTION_DUPLICATE_BODY,
            ));
        }
    }
    if param.r#type == SELECT && param.default.len() > 1 {
        return Err(ScriptError::new(
            format!("{at}/default"),
            catalog::CORE_RUNS_PARAM_SELECT_DEFAULT_BODY,
        ));
    }
    if let Some(i) = param
        .default
        .iter()
        .position(|value| !param.options.contains(value))
    {
        return Err(ScriptError::new(
            format!("{at}/default/{i}"),
            catalog::CORE_RUNS_PARAM_DEFAULT_NOT_OPTION_BODY,
        ));
    }
    Ok(())
}

/// A text value: bounded, and no control character but newline and tab. NUL is a control one.
pub(crate) fn check_value(value: &str, at: &str) -> Result<(), ScriptError> {
    if value.chars().count() > MAX_TEXT_VALUE {
        let text = texts::CoreRunsTextTooLongBody {
            max: &MAX_TEXT_VALUE,
        }
        .to_string();
        return Err(ScriptError::filled(
            at,
            catalog::CORE_RUNS_TEXT_TOO_LONG_BODY,
            text,
        ));
    }
    if value
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(ScriptError::new(at, catalog::CORE_RUNS_TEXT_CONTROL_BODY));
    }
    Ok(())
}

/// One parameter's value for a run. It may be a secret, so it has no `Debug` and no `Serialize`.
#[derive(Clone)]
pub struct ParamValue {
    pub name: String,
    pub secret: bool,
    /// The prompt form: text as is, a select's option, a multiselect joined by `, `.
    pub rendered: String,
    /// The environment form: a multiselect one per line.
    pub env: String,
}

#[derive(Default)]
pub struct Values {
    pub values: Vec<ParamValue>,
    /// Required parameters without a value.
    pub missing: Vec<String>,
}

/// Resolves a run dialog's values: defaults fill blanks, a select's value is one of its options,
/// text is bounded. The error is the text to show.
pub fn values(params: &[Param], given: &BTreeMap<String, Vec<String>>) -> Result<Values, String> {
    if let Some(name) = given
        .keys()
        .find(|name| !params.iter().any(|p| &p.name == *name))
    {
        return Err(format!("{name:?} is not a param of this script"));
    }
    let mut out = Values::default();
    for param in params {
        let given = given.get(&param.name).map_or(&[][..], Vec::as_slice);
        let values = resolve(param, given)?;
        if values.is_empty() && param.required {
            out.missing.push(param.name.clone());
        }
        out.values.push(ParamValue {
            name: param.name.clone(),
            secret: param.secret,
            rendered: values.join(", "),
            env: values.join("\n"),
        });
    }
    Ok(out)
}

fn resolve<'a>(param: &'a Param, given: &'a [String]) -> Result<&'a [String], String> {
    let text = param.r#type == TEXT;
    let one = || format!("{} takes one value", param.name);
    if text && given.len() > 1 {
        return Err(one());
    }
    let blank = given.is_empty() || (text && given[0].is_empty());
    let values = if blank { &param.default } else { given };
    if param.r#type == SELECT && values.len() > 1 {
        return Err(one());
    }
    for value in values {
        if text {
            check_value(value, "").map_err(|e| format!("{} {e}", param.name))?;
        } else if !param.options.contains(value) {
            return Err(format!(
                "value {value:?} is not an option of {}",
                param.name
            ));
        }
    }
    Ok(values)
}
