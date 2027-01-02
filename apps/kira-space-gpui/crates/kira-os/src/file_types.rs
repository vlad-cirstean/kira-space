//! Which app opens a type of file, as `LaunchServices` has it. Only macOS has this; elsewhere
//! nothing is [`supported`]. [`set_default`] waits for the system, so never call it on the main
//! thread.

use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct App {
    pub path: String,
    pub bundle_id: String,
    pub name: String,
}

/// What the system declares for an extension.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContentType {
    /// Empty when the system has no type at all.
    pub uti: String,
    /// Declared and text. `ts` is not: the system has it as a video.
    pub usable: bool,
}

#[derive(Debug)]
pub enum SetError {
    Unsupported,
    Refused(String),
    AppNotFound(String),
    TimedOut,
}

impl fmt::Display for SetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => {
                f.write_str("default apps can be changed only in the installed macOS app")
            }
            Self::Refused(why) => f.write_str(why),
            Self::AppNotFound(path) => write!(f, "app not found: {path}"),
            Self::TimedOut => f.write_str("timed out waiting for the system"),
        }
    }
}

impl std::error::Error for SetError {}

pub fn supported() -> bool {
    cfg!(target_os = "macos")
}

pub fn resolve(extension: &str) -> ContentType {
    platform::resolve(extension)
}

/// The app that opens the type `uti`.
pub fn default_app(uti: &str) -> Option<App> {
    platform::default_app(uti)
}

/// Makes the app at `app_path` open the type `uti`. macOS may first ask the person.
///
/// # Errors
///
/// [`SetError`].
pub fn set_default(uti: &str, app_path: &str) -> Result<(), SetError> {
    platform::set_default(uti, app_path)
}

/// The running app.
pub fn this_app() -> App {
    platform::this_app()
}

#[cfg(target_os = "macos")]
mod platform {
    use std::sync::mpsc;
    use std::time::Duration;

    use block2::RcBlock;
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSBundle, NSError, NSString, NSURL};
    use objc2_uniform_type_identifiers::{UTType, UTTypeText};

    use super::{App, ContentType, SetError};

    const SET_LIMIT: Duration = Duration::from_secs(10);

    // Each call has its own autorelease pool: the callers' threads have none.

    pub(super) fn resolve(extension: &str) -> ContentType {
        autoreleasepool(|_| {
            let extension = NSString::from_str(extension);
            let Some(found) = UTType::typeWithFilenameExtension(&extension) else {
                return ContentType::default();
            };
            // SAFETY: a constant of the framework.
            let text = unsafe { UTTypeText };
            ContentType {
                uti: found.identifier().to_string(),
                usable: !found.isDynamic() && found.conformsToType(text),
            }
        })
    }

    pub(super) fn default_app(uti: &str) -> Option<App> {
        autoreleasepool(|_| {
            let kind = UTType::typeWithIdentifier(&NSString::from_str(uti))?;
            let url = NSWorkspace::sharedWorkspace().URLForApplicationToOpenContentType(&kind)?;
            let bundle = NSBundle::bundleWithURL(&url)?;
            Some(app(&bundle, &url))
        })
    }

    pub(super) fn set_default(uti: &str, app_path: &str) -> Result<(), SetError> {
        autoreleasepool(|_| {
            let gone = || SetError::AppNotFound(app_path.to_owned());
            let kind = UTType::typeWithIdentifier(&NSString::from_str(uti)).ok_or_else(gone)?;
            let url = NSURL::fileURLWithPath(&NSString::from_str(app_path));
            NSBundle::bundleWithURL(&url).ok_or_else(gone)?;
            let (answer, answered) = mpsc::channel();
            let done = RcBlock::new(move |error: *mut NSError| {
                // SAFETY: the system passes nil or an error that lives through this call.
                let refused =
                    unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
                // Nobody listens after the time limit.
                answer.send(refused).ok();
            });
            NSWorkspace::sharedWorkspace()
                .setDefaultApplicationAtURL_toOpenContentType_completionHandler(
                    &url,
                    &kind,
                    Some(&done),
                );
            match answered.recv_timeout(SET_LIMIT) {
                Ok(None) => Ok(()),
                Ok(Some(refused)) => Err(SetError::Refused(refused)),
                Err(_) => Err(SetError::TimedOut),
            }
        })
    }

    pub(super) fn this_app() -> App {
        autoreleasepool(|_| {
            let bundle = NSBundle::mainBundle();
            let url = bundle.bundleURL();
            app(&bundle, &url)
        })
    }

    fn app(bundle: &NSBundle, url: &NSURL) -> App {
        let info = |key: &str| {
            let value = bundle.objectForInfoDictionaryKey(&NSString::from_str(key))?;
            value.downcast::<NSString>().ok().map(|s| s.to_string())
        };
        let path = url.path().map(|p| p.to_string()).unwrap_or_default();
        let name = info("CFBundleDisplayName")
            .or_else(|| info("CFBundleName"))
            .unwrap_or_else(|| {
                std::path::Path::new(&path)
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            });
        App {
            bundle_id: bundle
                .bundleIdentifier()
                .map(|id| id.to_string())
                .unwrap_or_default(),
            name,
            path,
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use super::{App, ContentType, SetError};

    pub(super) fn resolve(_: &str) -> ContentType {
        ContentType::default()
    }

    pub(super) fn default_app(_: &str) -> Option<App> {
        None
    }

    pub(super) fn set_default(_: &str, _: &str) -> Result<(), SetError> {
        Err(SetError::Unsupported)
    }

    pub(super) fn this_app() -> App {
        App::default()
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// Reads only.
    #[test]
    fn reads_what_the_system_declares() {
        let text = resolve("txt");
        assert_eq!(text.uti, "public.plain-text");
        assert!(text.usable);
        assert!(default_app(&text.uti).is_some_and(|app| !app.path.is_empty()));
        assert!(!this_app().path.is_empty());
    }
}
