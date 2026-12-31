//! The test app a context runs on: the plain one of the specs, or one that can also paint a picture
//! of its window, which needs a renderer from the start.

use std::sync::Arc;

use gpui::{
    AnyWindowHandle, App, AppContext as _, BackgroundExecutor, Context, Entity, HeadlessAppContext,
    OperatingSystem, Pixels, PlatformTextSystem, Render, Size, TestAppContext, TestDispatcher,
    Window,
};

use crate::protocol::{Error, ErrorKind};

/// `HeadlessAppContext::update` runs no effect cycle, so nothing would be released. An entity
/// update does.
pub(crate) struct Painting {
    anchor: Entity<()>,
    cx: HeadlessAppContext,
}

impl Painting {
    fn update<R>(&mut self, run: impl FnOnce(&mut App) -> R) -> R {
        self.cx.update_entity(&self.anchor, |(), cx| run(cx))
    }
}

/// A window that a draw leaves dirty forever must not hang the host.
const MAX_DRAWS: usize = 120;

pub(crate) enum Cx {
    Plain(TestAppContext),
    Pixels(Painting),
}

#[cfg(target_os = "linux")]
fn pixels(text_system: Arc<dyn PlatformTextSystem>) -> Result<Cx, Error> {
    // Asked for here, so that a machine without a driver is an error and not an empty picture.
    gpui_renderer_wgpu::WgpuHeadlessRenderer::new()
        .map_err(|error| Error::bad(format!("no renderer for pictures: {error:#}")))?;
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(gpui_kit_assets::AllAssets),
        || {
            let renderer = gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?;
            Ok(Some(Box::new(renderer) as _))
        },
    );
    let anchor = cx.new(|_| ());
    Ok(Cx::Pixels(Painting { anchor, cx }))
}

#[cfg(not(target_os = "linux"))]
fn pixels(_: Arc<dyn PlatformTextSystem>) -> Result<Cx, Error> {
    Err(Error::bad("pictures are drawn on Linux only"))
}

impl Cx {
    pub(crate) fn new(
        text_system: Arc<dyn PlatformTextSystem>,
        with_pixels: bool,
    ) -> Result<Self, Error> {
        let mut cx = if with_pixels {
            pixels(text_system)?
        } else {
            let dispatcher = TestDispatcher::new(0);
            Self::Plain(TestAppContext::build_with_text_system(
                dispatcher,
                None,
                text_system,
            ))
        };
        // A window draws once per frame, not after every task as a test app would.
        cx.update(|app| app.set_hold_draws(true));
        Ok(cx)
    }

    /// Tells the app it runs on macOS.
    pub(crate) fn report_mac(&mut self) -> Result<(), Error> {
        let Self::Plain(cx) = self else {
            return Err(Error::bad("a picture run cannot change the platform"));
        };
        let mut info = cx.update(|app| app.platform_info());
        info.os = OperatingSystem::Mac;
        cx.set_platform_info(info);
        Ok(())
    }

    pub(crate) fn update<R>(&mut self, run: impl FnOnce(&mut App) -> R) -> R {
        match self {
            Self::Plain(cx) => cx.update(run),
            Self::Pixels(cx) => cx.update(run),
        }
    }

    /// Parks, draws the dirty windows, and repeats while a draw leaves work.
    pub(crate) fn run_until_parked(&mut self) {
        for _ in 0..MAX_DRAWS {
            self.park();
            if self.update(|app| app.draw_dirty_windows()) == 0 {
                break;
            }
        }
    }

    /// Runs the tasks without drawing.
    pub(crate) fn park(&mut self) {
        match self {
            Self::Plain(cx) => cx.run_until_parked(),
            Self::Pixels(painting) => painting.cx.run_until_parked(),
        }
    }

    pub(crate) fn executor(&self) -> BackgroundExecutor {
        match self {
            Self::Plain(cx) => cx.executor(),
            Self::Pixels(painting) => painting.cx.background_executor.clone(),
        }
    }

    /// Runs the clock to the next timer; `false` when none is pending.
    pub(crate) fn advance_to_next_timer(&self) -> bool {
        self.executor()
            .dispatcher()
            .as_test()
            .is_some_and(TestDispatcher::advance_clock_to_next_timer)
    }

    pub(crate) fn open_window<V: Render + 'static>(
        &mut self,
        size: Size<Pixels>,
        build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
    ) -> Result<AnyWindowHandle, Error> {
        match self {
            Self::Plain(cx) => Ok(cx.open_window(size, build).into()),
            Self::Pixels(painting) => painting
                .cx
                .open_window(size, |window, app| app.new(|cx| build(window, cx)))
                .map(Into::into)
                .map_err(|error| Error::new(ErrorKind::Closed, format!("no window: {error:#}"))),
        }
    }

    pub(crate) fn resize(&mut self, window: AnyWindowHandle, size: Size<Pixels>) {
        match self {
            Self::Plain(cx) => cx.simulate_window_resize(window, size),
            Self::Pixels(cx) => {
                cx.update(|app| {
                    app.update_window(window, |_, window, cx| {
                        window.resize(size);
                        // The test platform's resize calls nobody back.
                        window.bounds_changed(cx);
                    })
                    .ok();
                });
            }
        }
    }
}
