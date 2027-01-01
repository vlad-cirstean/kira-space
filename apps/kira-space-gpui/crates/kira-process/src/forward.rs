//! `AsyncRead` and `AsyncWrite` for a type that hands them to one of its fields.

/// `AsyncRead` of `$name` is that of its field `$field`.
#[macro_export]
macro_rules! forward_read {
    ($name:ty, $field:ident) => {
        impl tokio::io::AsyncRead for $name {
            fn poll_read(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
                buf: &mut tokio::io::ReadBuf<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::pin::Pin::new(&mut self.$field).poll_read(cx, buf)
            }
        }
    };
}

/// `AsyncWrite` of `$name` is that of its field `$field`.
#[macro_export]
macro_rules! forward_write {
    ($name:ty, $field:ident) => {
        impl tokio::io::AsyncWrite for $name {
            fn poll_write(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
                buf: &[u8],
            ) -> std::task::Poll<std::io::Result<usize>> {
                std::pin::Pin::new(&mut self.$field).poll_write(cx, buf)
            }

            fn poll_flush(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::pin::Pin::new(&mut self.$field).poll_flush(cx)
            }

            fn poll_shutdown(
                mut self: std::pin::Pin<&mut Self>,
                cx: &mut std::task::Context<'_>,
            ) -> std::task::Poll<std::io::Result<()>> {
                std::pin::Pin::new(&mut self.$field).poll_shutdown(cx)
            }
        }
    };
}

/// [`forward_read`] and [`forward_write`].
#[macro_export]
macro_rules! forward_io {
    ($name:ty, $field:ident) => {
        $crate::forward_read!($name, $field);
        $crate::forward_write!($name, $field);
    };
}
