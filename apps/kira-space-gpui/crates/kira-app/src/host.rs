//! The calls the backend makes to the desktop. A call without an implementation answers
//! `E_UNAVAILABLE` and names the phase that builds it: none succeeds silently.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, SyncSender};

use gpui::{App, ClipboardItem, Image, ImageFormat, PathPromptOptions};
use kira_backend::message::WireError;
use kira_backend::{HostCalls, HostResult, codes};
use kira_wire::hostcall::{
    ClipboardTextResult, Empty, Notification, NotifyClearArgs, OpenDirectoryArgs, OpenFileArgs,
    PathArgs, PathResult, PathsResult, SaveFileArgs, SetImageArgs, ShortcutArgs, UrlArgs,
    WindowKeyArgs, WindowOpenArgs, WindowResult, WindowTitleArgs,
};

use crate::lifecycle::Lifecycle;
use crate::window;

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

    fn pick(&self, options: PathPromptOptions) -> HostResult<Vec<PathBuf>> {
        self.ask(move |cx, reply| {
            let picked = cx.prompt_for_paths(options);
            cx.spawn(async move |_| {
                reply.send(match picked.await {
                    Ok(Ok(paths)) => Ok(paths.unwrap_or_default()),
                    Ok(Err(error)) => Err(error_of(codes::INTERNAL, &error)),
                    Err(_) => Err(closing()),
                });
            })
            .detach();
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

macro_rules! unavailable {
    ($($name:ident($args:ident) -> $result:ident, $owner:literal;)*) => {
        $(
            fn $name(&self, _: $args) -> HostResult<$result> {
                Err(error_of(
                    codes::UNAVAILABLE,
                    &concat!(stringify!($name), " is built in ", $owner),
                ))
            }
        )*
    };
}

impl HostCalls for Host {
    // The pattern filter of a file dialog has no GPUI counterpart: the dialog lists every file.
    fn dialog_save_file(&self, args: SaveFileArgs) -> HostResult<PathResult> {
        self.ask(move |cx, reply| {
            let chosen = cx.prompt_for_new_path(
                std::path::Path::new(&args.directory),
                (!args.filename.is_empty()).then_some(args.filename.as_str()),
            );
            cx.spawn(async move |_| {
                reply.send(match chosen.await {
                    Ok(Ok(path)) => Ok(PathResult {
                        path: path.map(|path| path_text(&path)).unwrap_or_default(),
                    }),
                    Ok(Err(error)) => Err(error_of(codes::INTERNAL, &error)),
                    Err(_) => Err(closing()),
                });
            })
            .detach();
        })
    }

    fn dialog_open_file(&self, args: OpenFileArgs) -> HostResult<PathResult> {
        let paths = self.pick(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: prompt(&args.title),
        })?;
        Ok(PathResult {
            path: paths
                .first()
                .map(|path| path_text(path))
                .unwrap_or_default(),
        })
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
        let paths = self.pick(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: prompt(&args.title),
        })?;
        Ok(PathResult {
            path: paths
                .first()
                .map(|path| path_text(path))
                .unwrap_or_default(),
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
        let path = PathBuf::from(
            args.paths
                .first()
                .ok_or_else(|| bad_request("no image path"))?,
        );
        let format = image_format(&path).ok_or_else(|| bad_request("not an image file"))?;
        let bytes = std::fs::read(&path).map_err(|error| error_of(codes::INTERNAL, &error))?;
        self.ask(move |cx, reply| {
            cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(format, bytes)));
            reply.send(Ok(Empty::default()));
        })
    }

    fn browser_open_url(&self, args: UrlArgs) -> HostResult<Empty> {
        let scheme = args.url.split_once(':').map(|(scheme, _)| scheme);
        if !scheme
            .is_some_and(|s| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"))
        {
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

    unavailable! {
        shortcut_register(ShortcutArgs) -> Empty, "P963";
        shortcut_unregister(ShortcutArgs) -> Empty, "P963";
        notify_show(Notification) -> Empty, "P963";
        notify_clear(NotifyClearArgs) -> Empty, "P963";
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
