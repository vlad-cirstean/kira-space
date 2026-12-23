//! Links that leave the app.

use gpui::App;
use kira_backend::Call;
use kira_wire::bridge::{LINK_SERVICE_OPEN_EXTERNAL, LinkOpenExternalArgs};

/// Opens `url` in the system's browser. The backend refuses anything but http and https.
pub fn open_url(url: &str, cx: &App) -> Call<()> {
    let args = LinkOpenExternalArgs {
        url: url.to_owned(),
    };
    kira_query::client::call(LINK_SERVICE_OPEN_EXTERNAL, (args,), cx)
}
