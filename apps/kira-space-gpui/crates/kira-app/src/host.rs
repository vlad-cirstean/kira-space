//! The calls the backend makes to the desktop. A call without an implementation answers
//! `E_UNAVAILABLE` and names the phase that builds it: none succeeds silently.

use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, SyncSender};

use gpui::{App, ImageFormat, PathPromptOptions};
use kira_backend::message::WireError;
use kira_backend::{HostCalls, HostResult, codes};
use kira_wire::hostcall::{
    ClipboardTextResult, ConfirmResult, Empty, Notification, NotifyClearArgs, OpenDirectoryArgs,
    OpenFileArgs, PathArgs, PathResult, PathsResult, SaveFileArgs, SetImageArgs, ShortcutArgs,
    UrlArgs, WindowKeyArgs, WindowOpenArgs, WindowResult, WindowTitleArgs,
};

use crate::lifecycle::Lifecycle;
use crate::{new_key, os_events, shortcut, window};

/// Work for the UI thread. A host call runs on a thread of its own and sends one of these.
pub(crate) type UiJob = Box<dyn FnOnce(&mut App) + Send>;

/// The answer of a job, which the call is blocked on.
pub(crate) struct Reply<R>(SyncSender<HostResult<R>>);

impl<R> Reply<R> {
    pub(crate) fn send(self, answer: HostResult<R>) {
        // The call was cancelled or the app is ending: nobody reads the answer.
        self.0.send(answer).ok();
    }
}

pub(crate) struct Host {
    ui: async_channel::Sender<UiJob>,
    lifecycle: Lifecycle,
}

impl Host {
    pub(crate) fn new(ui: async_channel::Sender<UiJob>, lifecycle: Lifecycle) -> Self {
        Self { ui, lifecycle }
    }

    /// Runs `job` on the UI thread and waits for its reply.
    fn ask<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut App, Reply<R>) + Send + 'static,
    ) -> HostResult<R> {
        let (reply, answer) = mpsc::sync_channel(1);
        self.ui
            .send_blocking(Box::new(move |cx| job(cx, Reply(reply))))
            .map_err(|_| closing())?;
        answer.recv().map_err(|_| closing())?
    }

    /// Opens a system dialog on the UI thread and maps what it answers.
    fn dialog<T, R: Send + 'static, Er, C, F>(
        &self,
        open: impl FnOnce(&mut App) -> F + Send + 'static,
        map: impl FnOnce(T) -> R + Send + 'static,
    ) -> HostResult<R>
    where
        T: 'static,
        Er: std::fmt::Display,
        F: Future<Output = Result<Result<T, Er>, C>> + 'static,
    {
        self.ask(move |cx, reply| {
            let answer = open(cx);
            cx.spawn(async move |_| {
                reply.send(match answer.await {
                    Ok(Ok(value)) => Ok(map(value)),
                    Ok(Err(error)) => Err(error_of(codes::INTERNAL, &error)),
                    Err(_) => Err(closing()),
                });
            })
            .detach();
        })
    }

    fn pick(&self, options: PathPromptOptions) -> HostResult<Vec<PathBuf>> {
        self.dialog(
            move |cx| cx.prompt_for_paths(options),
            Option::unwrap_or_default,
        )
    }

    /// One file or directory dialog, answered with the first path.
    fn pick_first(&self, files: bool, title: &str) -> HostResult<PathResult> {
        let paths = self.pick(PathPromptOptions {
            files,
            directories: !files,
            multiple: false,
            prompt: prompt(title),
        })?;
        Ok(PathResult {
            path: paths
                .first()
                .map(|path| path_text(path))
                .unwrap_or_default(),
        })
    }
}

fn error_of(code: &str, message: &dyn std::fmt::Display) -> WireError {
    WireError {
        code: code.into(),
        message: message.to_string(),
        details: None,
    }
}

fn closing() -> WireError {
    error_of(codes::UNAVAILABLE, &"the app is closing")
}

fn bad_request(message: &str) -> WireError {
    error_of(codes::BAD_REQUEST, &message)
}

fn chord_answer(done: anyhow::Result<()>) -> HostResult<Empty> {
    match done {
        Ok(()) => Ok(Empty::default()),
        Err(error) => Err(error_of(codes::INTERNAL, &error)),
    }
}

fn path_text(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

fn prompt(title: &str) -> Option<gpui::SharedString> {
    (!title.is_empty()).then(|| title.to_owned().into())
}

fn image_format(path: &std::path::Path) -> Option<ImageFormat> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::Webp,
        "gif" => ImageFormat::Gif,
        "bmp" => ImageFormat::Bmp,
        "tif" | "tiff" => ImageFormat::Tiff,
        _ => return None,
    })
}

impl HostCalls for Host {
    // The pattern filter of a file dialog has no GPUI counterpart: the dialog lists every file.
    fn dialog_save_file(&self, args: SaveFileArgs) -> HostResult<PathResult> {
        self.dialog(
            move |cx| {
                cx.prompt_for_new_path(
                    std::path::Path::new(&args.directory),
                    (!args.filename.is_empty()).then_some(args.filename.as_str()),
                )
            },
            |path| PathResult {
                path: path.map(|path| path_text(&path)).unwrap_or_default(),
            },
        )
    }

    fn dialog_open_file(&self, args: OpenFileArgs) -> HostResult<PathResult> {
        self.pick_first(true, &args.title)
    }

    fn dialog_open_files(&self, args: OpenFileArgs) -> HostResult<PathsResult> {
        let paths = self.pick(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: prompt(&args.title),
        })?;
        Ok(PathsResult {
            paths: paths.iter().map(|path| path_text(path)).collect(),
        })
    }

    fn dialog_open_directory(&self, args: OpenDirectoryArgs) -> HostResult<PathResult> {
        self.pick_first(false, &args.title)
    }

    fn dialog_confirm_new_key(&self, _: Empty) -> HostResult<ConfirmResult> {
        self.ask(|cx, reply| {
            new_key::ask(
                move |confirmed| reply.send(Ok(ConfirmResult { confirmed })),
                cx,
            );
        })
    }

    fn clipboard_text(&self, _: Empty) -> HostResult<ClipboardTextResult> {
        self.ask(|cx, reply| {
            let text = cx.read_from_clipboard().and_then(|item| item.text());
            reply.send(Ok(ClipboardTextResult {
                ok: text.is_some(),
                text: text.unwrap_or_default(),
            }));
        })
    }

    fn clipboard_set_image(&self, args: SetImageArgs) -> HostResult<Empty> {
        let paths: Vec<PathBuf> = args.paths.iter().map(PathBuf::from).collect();
        let first = paths.first().ok_or_else(|| bad_request("no image path"))?;
        let format = image_format(first).ok_or_else(|| bad_request("not an image file"))?;
        // Read here: off the UI thread, and before the clipboard is touched.
        let images = paths
            .into_iter()
            .map(|path| std::fs::read(&path).map(|bytes| (path, bytes)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error_of(codes::INTERNAL, &error))?;
        self.ask(move |cx, reply| {
            reply.send(if crate::platform::copy_images(format, images, cx) {
                Ok(Empty::default())
            } else {
                Err(error_of(
                    codes::INTERNAL,
                    &"the clipboard refused the images",
                ))
            });
        })
    }

    fn browser_open_url(&self, args: UrlArgs) -> HostResult<Empty> {
        if !kira_core::external::is_web_url(&args.url) {
            return Err(bad_request("only http and https links open"));
        }
        self.ask(move |cx, reply| {
            cx.open_url(&args.url);
            reply.send(Ok(Empty::default()));
        })
    }

    fn file_open(&self, args: PathArgs) -> HostResult<Empty> {
        if args.path.is_empty() {
            return Err(bad_request("no path"));
        }
        self.ask(move |cx, reply| {
            cx.open_with_system(std::path::Path::new(&args.path));
            reply.send(Ok(Empty::default()));
        })
    }

    fn file_reveal(&self, args: PathArgs) -> HostResult<Empty> {
        if args.path.is_empty() {
            return Err(bad_request("no path"));
        }
        self.ask(move |cx, reply| {
            cx.reveal_path(std::path::Path::new(&args.path));
            reply.send(Ok(Empty::default()));
        })
    }

    fn window_open(&self, args: WindowOpenArgs) -> HostResult<Empty> {
        self.ask(move |cx, reply| {
            window::open(&args, cx);
            reply.send(Ok(Empty::default()));
        })
    }

    fn window_close(&self, args: WindowKeyArgs) -> HostResult<WindowResult> {
        self.ask(move |cx, reply| {
            reply.send(Ok(WindowResult {
                found: window::request_close(&args.key, cx),
            }));
        })
    }

    fn window_raise(&self, args: WindowKeyArgs) -> HostResult<WindowResult> {
        self.ask(move |cx, reply| {
            reply.send(Ok(WindowResult {
                found: window::raise(&args.key, cx),
            }));
        })
    }

    fn window_set_title(&self, args: WindowTitleArgs) -> HostResult<WindowResult> {
        self.ask(move |cx, reply| {
            reply.send(Ok(WindowResult {
                found: window::set_title(&args.key, &args.title, cx),
            }));
        })
    }

    fn shortcut_register(&self, args: ShortcutArgs) -> HostResult<Empty> {
        self.ask(move |cx, reply| {
            reply.send(chord_answer(shortcut::register(&args.accelerator, cx)));
        })
    }

    fn shortcut_unregister(&self, args: ShortcutArgs) -> HostResult<Empty> {
        self.ask(move |cx, reply| {
            reply.send(chord_answer(shortcut::unregister(&args.accelerator, cx)));
        })
    }

    fn notify_show(&self, note: Notification) -> HostResult<Empty> {
        self.ask(move |cx, reply| {
            reply.send(if os_events::show_notification(note, cx) {
                Ok(Empty::default())
            } else {
                Err(error_of(
                    codes::UNAVAILABLE,
                    &"notifications need the app bundle",
                ))
            });
        })
    }

    fn notify_clear(&self, args: NotifyClearArgs) -> HostResult<Empty> {
        self.ask(move |cx, reply| {
            cx.dismiss_system_notification(&args.id).detach();
            reply.send(Ok(Empty::default()));
        })
    }

    fn app_exit(&self, _: Empty) -> HostResult<Empty> {
        // Set before the job runs, so the end of the backend that follows is not read as a crash.
        self.lifecycle.exiting.store(true, Ordering::SeqCst);
        self.ui
            .send_blocking(Box::new(|cx| cx.quit()))
            .map_err(|_| closing())?;
        Ok(Empty::default())
    }
}
