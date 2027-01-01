//! The statements of this crate.

kira_svc_store::statements! {
    SETTINGS_ALL = "SELECT key, value FROM settings";
    SETTINGS_PUT = "INSERT INTO settings (key, value) VALUES (?1, ?2) \
                    ON CONFLICT (key) DO UPDATE SET value = excluded.value";
    LAYOUT_ALL = "SELECT key, value FROM ui_layout";
    LAYOUT_PUT = "INSERT INTO ui_layout (key, value) VALUES (?1, ?2) \
                  ON CONFLICT (key) DO UPDATE SET value = excluded.value";
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_statements_of_this_crate_prepare() {
        kira_svc_store::testkit::check(super::ALL).unwrap();
    }
}
