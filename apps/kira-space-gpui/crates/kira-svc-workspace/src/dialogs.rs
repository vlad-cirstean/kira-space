//! `FilesService`: the system file dialogs, which the app shows.

use std::path::{Path, PathBuf};

use kira_files::Service as Files;
use kira_messages::text::backend::StudioFileReadFailedError;
use kira_service::{Ctx, ServiceError, codes};
use kira_wire::bridge::{
    ChosenFile, FileFilter, FilesChooseFolderResult, FilesChooseOpenArgs,
    FilesChooseOpenManyResult, FilesChooseOpenResult, FilesChooseSaveResult,
};
use kira_wire::hostcall::{OpenDirectoryArgs, OpenFileArgs, SaveFileArgs};

/// The one extension set the open panel applies. A group with `*` drops them all.
fn dialog_filter(filters: &[FileFilter]) -> Option<(String, String)> {
    let extensions: Vec<&String> = filters.iter().flat_map(|f| &f.extensions).collect();
    if extensions.is_empty() || extensions.iter().any(|extension| *extension == "*") {
        return None;
    }
    let patterns: Vec<String> = extensions.iter().map(|e| format!("*.{e}")).collect();
    Some((filters[0].name.clone(), patterns.join(";")))
}

fn open_args(args: FilesChooseOpenArgs) -> OpenFileArgs {
    let (filter_name, filter_pattern) = dialog_filter(&args.filters).unwrap_or_default();
    OpenFileArgs {
        title: args.title,
        filter_name,
        filter_pattern,
    }
}

/// A host failure is the service's own failure; a cancel stays a cancel.
fn host_failed(mut error: ServiceError) -> ServiceError {
    if error.code != codes::CANCELLED {
        error.code = codes::INTERNAL.to_owned();
    }
    error
}

async fn chosen(ctx: &Ctx, paths: Vec<String>) -> Result<Vec<ChosenFile>, ServiceError> {
    ctx.blocking(move || {
        paths
            .into_iter()
            .map(|path| {
                let info = Files::host().stat(Path::new(&path)).map_err(|error| {
                    let text = StudioFileReadFailedError {
                        path: &path,
                        detail: &error,
                    };
                    ServiceError::text(codes::INTERNAL, text)
                })?;
                let name = Path::new(&path).file_name().unwrap_or_default();
                Ok(ChosenFile {
                    name: name.to_string_lossy().into_owned(),
                    size: info.size as i64,
                    path,
                })
            })
            .collect()
    })
    .await?
}

#[derive(Default)]
pub struct FilesService;

impl FilesService {
    /// # Errors
    ///
    /// When the app cannot show the dialog or a chosen file cannot be read.
    pub async fn choose_save(
        &self,
        ctx: &Ctx,
        default_name: &str,
    ) -> Result<FilesChooseSaveResult, ServiceError> {
        if default_name.is_empty() {
            return Err(ServiceError::required("defaultName"));
        }
        // The last part only: a `/` of an S3 key would read as a folder.
        let filename = Path::new(default_name)
            .file_name()
            .map_or(default_name.into(), |name| name.to_string_lossy());
        let downloads = std::env::var_os("HOME")
            .map(|home| PathBuf::from(home).join("Downloads"))
            .unwrap_or_default();
        let args = SaveFileArgs {
            directory: downloads.to_string_lossy().into_owned(),
            filename: filename.into_owned(),
        };
        let path = ctx
            .host()
            .call("dialog.saveFile", move |host| host.dialog_save_file(args))
            .await
            .map_err(host_failed)?
            .path;
        Ok(FilesChooseSaveResult {
            canceled: path.is_empty(),
            file_path: (!path.is_empty()).then_some(path),
        })
    }

    /// # Errors
    ///
    /// When the app cannot show the dialog or a chosen file cannot be read.
    pub async fn choose_open(
        &self,
        ctx: &Ctx,
        args: FilesChooseOpenArgs,
    ) -> Result<FilesChooseOpenResult, ServiceError> {
        let args = open_args(args);
        let path = ctx
            .host()
            .call("dialog.openFile", move |host| host.dialog_open_file(args))
            .await
            .map_err(host_failed)?
            .path;
        let paths = (!path.is_empty()).then_some(path).into_iter().collect();
        let file = chosen(ctx, paths).await?.pop();
        Ok(FilesChooseOpenResult {
            canceled: file.is_none(),
            file,
        })
    }

    /// # Errors
    ///
    /// When the app cannot show the dialog or a chosen file cannot be read.
    pub async fn choose_open_many(
        &self,
        ctx: &Ctx,
        args: FilesChooseOpenArgs,
    ) -> Result<FilesChooseOpenManyResult, ServiceError> {
        let args = open_args(args);
        let paths = ctx
            .host()
            .call("dialog.openFiles", move |host| host.dialog_open_files(args))
            .await
            .map_err(host_failed)?
            .paths;
        let files = chosen(ctx, paths).await?;
        Ok(FilesChooseOpenManyResult {
            canceled: files.is_empty(),
            files,
        })
    }

    /// # Errors
    ///
    /// When the app cannot show the dialog or a chosen file cannot be read.
    pub async fn choose_folder(
        &self,
        ctx: &Ctx,
        title: String,
    ) -> Result<FilesChooseFolderResult, ServiceError> {
        let args = OpenDirectoryArgs { title };
        let path = ctx
            .host()
            .call("dialog.openDirectory", move |host| {
                host.dialog_open_directory(args)
            })
            .await
            .map_err(host_failed)?
            .path;
        Ok(FilesChooseFolderResult {
            canceled: path.is_empty(),
            path: (!path.is_empty()).then_some(path),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(name: &str, extensions: &[&str]) -> FileFilter {
        FileFilter {
            name: name.to_owned(),
            extensions: extensions.iter().map(|&e| e.to_owned()).collect(),
        }
    }

    #[test]
    fn filters_become_one_extension_set() {
        let any = [
            filter("SQLite database", &["sqlite", "db"]),
            filter("All files", &["*"]),
        ];
        assert_eq!(dialog_filter(&any), None);
        let two = [filter("Images", &["png", "jpg"]), filter("Text", &["txt"])];
        let expected = ("Images".to_owned(), "*.png;*.jpg;*.txt".to_owned());
        assert_eq!(dialog_filter(&two), Some(expected));
    }
}
