//! The UI and monospace fonts, carried in the binary so a host needs none installed.

use std::borrow::Cow;

/// Every face, for `TextSystem::add_fonts`.
pub fn all() -> Vec<Cow<'static, [u8]>> {
    [
        include_bytes!("../assets/fonts/Inter-Regular.otf").as_slice(),
        include_bytes!("../assets/fonts/Inter-Medium.otf"),
        include_bytes!("../assets/fonts/Inter-SemiBold.otf"),
        include_bytes!("../assets/fonts/Inter-Bold.otf"),
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
        include_bytes!("../assets/fonts/JetBrainsMono-Bold.ttf"),
    ]
    .into_iter()
    .map(Cow::Borrowed)
    .collect()
}
