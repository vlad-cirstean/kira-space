//! The file and folder dialogs. A dismissed dialog answers `None`.

use std::future::Future;

use gpui::{App, Context};
use kira_backend::CallError;
use kira_query::client;
use kira_query::error::error_text;
use kira_wire::bridge::{
    ChosenFile, FILES_SERVICE_CHOOSE_FOLDER, FILES_SERVICE_CHOOSE_OPEN,
    FILES_SERVICE_CHOOSE_OPEN_MANY, FILES_SERVICE_CHOOSE_SAVE, FilesChooseFolderArgs,
    FilesChooseOpenArgs, FilesChooseSaveArgs,
};

/// A folder.
pub fn choose_folder(
    title: String,
    cx: &App,
) -> impl Future<Output = Result<Option<String>, CallError>> + use<> {
    let args = FilesChooseFolderArgs { title };
    let call = client::call(FILES_SERVICE_CHOOSE_FOLDER, (args,), cx);
    async move {
        let chosen = call.wait().await?;
        Ok(chosen.path.filter(|p| !chosen.canceled && !p.is_empty()))
    }
}

/// [`choose_folder`] for a view: `then` hears a pick or why the dialog failed, never a dismissal.
pub fn ask_folder<V: 'static>(
    title: String,
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, Result<String, String>, &mut Context<V>) + 'static,
) {
    let chosen = choose_folder(title, cx);
    cx.spawn(async move |this, cx| {
        let Some(chosen) = chosen.await.transpose() else {
            return;
        };
        this.update(cx, |view, cx| {
            then(view, chosen.map_err(|error| error_text(&error)), cx);
            cx.notify();
        })
        .ok();
    })
    .detach();
}

/// One file to read.
pub fn choose_file(
    args: FilesChooseOpenArgs,
    cx: &App,
) -> impl Future<Output = Result<Option<ChosenFile>, CallError>> + use<> {
    let call = client::call(FILES_SERVICE_CHOOSE_OPEN, (args,), cx);
    async move {
        let chosen = call.wait().await?;
        Ok(chosen.file.filter(|_| !chosen.canceled))
    }
}

/// The paths of the files to read, at least one.
pub fn choose_files(
    args: FilesChooseOpenArgs,
    cx: &App,
) -> impl Future<Output = Result<Option<Vec<String>>, CallError>> + use<> {
    let call = client::call(FILES_SERVICE_CHOOSE_OPEN_MANY, (args,), cx);
    async move {
        let chosen = call.wait().await?;
        let paths: Vec<String> = chosen.files.into_iter().map(|f| f.path).collect();
        Ok((!chosen.canceled && !paths.is_empty()).then_some(paths))
    }
}

/// A path to write to.
pub fn choose_save(
    default_name: String,
    cx: &App,
) -> impl Future<Output = Result<Option<String>, CallError>> + use<> {
    let args = FilesChooseSaveArgs { default_name };
    let call = client::call(FILES_SERVICE_CHOOSE_SAVE, (args,), cx);
    async move {
        let chosen = call.wait().await?;
        Ok(chosen
            .file_path
            .filter(|p| !chosen.canceled && !p.is_empty()))
    }
}
