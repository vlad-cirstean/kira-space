//! HTTP request text computed locally: variable references, headers, collection order.

pub mod dynamic;
pub mod grpc;
pub mod headers;
pub mod order;
pub mod reference;
pub mod request;
pub mod template;
pub mod tree;
pub mod url;

/// The methods a request tab offers.
pub const HTTP_METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
