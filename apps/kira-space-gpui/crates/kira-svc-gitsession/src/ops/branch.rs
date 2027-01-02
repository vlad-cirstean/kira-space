use kira_git_porcelain::ops::{
    branch_create_and_switch_args, branch_create_args, branch_delete_args, branch_rename_args,
    branch_set_upstream_args, branch_unset_upstream_args, tag_create_args, tag_delete_args,
};
use kira_wire::gitsession::OpRequest;

use super::Prepared;
use crate::checks::valid_arg;
use crate::error::GitError;

pub(super) fn create(request: &OpRequest) -> Result<Prepared, GitError> {
    let (name, start) = (&request.name, &request.start_point);
    valid_arg("name", name)?;
    valid_arg("startPoint", start)?;
    let mut prepared = Prepared::run(if request.checkout {
        branch_create_and_switch_args(name, start)
    } else {
        branch_create_args(name, start)
    });
    if let Some(track) = &request.track {
        valid_arg("track", track)?;
        prepared.argv.push(branch_set_upstream_args(name, track));
        prepared.partial_note = Some(format!(
            "Branch {name} was created; setting its upstream failed."
        ));
    }
    Ok(prepared)
}

pub(super) fn delete(request: &OpRequest) -> Result<Prepared, GitError> {
    valid_arg("name", &request.name)?;
    Ok(Prepared::run(branch_delete_args(
        &request.name,
        request.force,
    )))
}

pub(super) fn rename(request: &OpRequest, unset_upstream: bool) -> Result<Prepared, GitError> {
    valid_arg("from", &request.from)?;
    valid_arg("to", &request.to)?;
    let mut prepared = Prepared::run(branch_rename_args(&request.from, &request.to));
    if unset_upstream {
        prepared.argv.push(branch_unset_upstream_args(&request.to));
    }
    Ok(prepared)
}

pub(super) fn tag_create(request: &OpRequest) -> Result<Prepared, GitError> {
    valid_arg("name", &request.name)?;
    valid_arg("target", &request.target)?;
    Ok(Prepared::run(tag_create_args(
        &request.name,
        &request.target,
        request.message.as_deref(),
        request.force,
    )))
}

pub(super) fn tag_delete(request: &OpRequest) -> Result<Prepared, GitError> {
    valid_arg("name", &request.name)?;
    Ok(Prepared::run(tag_delete_args(&request.name)))
}
