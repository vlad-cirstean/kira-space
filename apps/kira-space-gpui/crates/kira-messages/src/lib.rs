//! The texts of the catalog, for the app and the backend. A missing key, and a missing or extra
//! placeholder of a backend text, do not compile.

#![forbid(unsafe_code)]

pub mod message;

pub mod messages {
    /// One constant per message, in a module per top-level key: `common::ERROR_CONTRACT_BODY`.
    pub mod catalog {
        include!(concat!(env!("OUT_DIR"), "/messages.rs"));
    }
}

pub mod text {
    /// A struct per `backend.*` message with placeholders:
    /// `ErrorDisconnectedBody { name: &target }.to_string()`. A message without placeholders is its
    /// catalog constant's `text()`.
    pub mod backend {
        include!(concat!(env!("OUT_DIR"), "/backend_texts.rs"));
    }
}

#[cfg(test)]
mod tests {
    use super::messages::catalog::backend::ERROR_DISCONNECTED_BODY;
    use super::text::backend::ErrorDisconnectedBody;

    #[test]
    fn a_value_is_not_read_for_placeholders() {
        let template = ERROR_DISCONNECTED_BODY.text();
        assert_eq!(
            ErrorDisconnectedBody { name: &"{name}" }.to_string(),
            template
        );
        assert_eq!(
            ErrorDisconnectedBody { name: &7 }.to_string(),
            template.replace("{name}", "7")
        );
    }
}
