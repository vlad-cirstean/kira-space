//! Freed heap handed back to the kernel. glibc keeps it otherwise, so a large comparison stays in
//! the resident size after its temporaries are gone.

use gpui::App;

/// Releases free pages now, on the calling thread; does nothing off glibc.
pub fn release_now() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: releases only free pages; live allocations are untouched.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// `release_now` off the UI thread, for after a large piece of work. It starts once the running
/// foreground task has ended, so what that task holds is dropped, and behind the syntax trees
/// still being freed in the background.
pub fn release_freed(cx: &mut App) {
    cx.spawn(async move |_| gpui_component::highlighter::after_tree_drops(release_now))
        .detach();
}
