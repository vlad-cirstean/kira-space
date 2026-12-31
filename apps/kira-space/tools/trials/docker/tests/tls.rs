//! The TLS rules of a context, against a proxy in front of the local engine.

mod common {
    pub mod run;
    pub mod socket;
    pub mod tmp;
}

use std::path::Path;
use std::sync::Arc;

use common::run::run;
use common::socket::SOCKET;
use common::tmp::tmp;
use rustls_pki_types::pem::PemObject as _;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};
use trial_docker::{Endpoint, Engine, Tls};

/// `<name>-ca.pem`, and a server and client certificate signed by it.
fn authority(dir: &Path, name: &str) {
    let ca = format!("{name}-ca");
    run(
        "openssl",
        &[
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=ca",
            "-keyout",
            &format!("{ca}.key"),
            "-out",
            &format!("{ca}.pem"),
        ],
        dir,
    );
    for (leaf, ext) in [
        (
            "server",
            "subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\n",
        ),
        ("client", "extendedKeyUsage=clientAuth\n"),
    ] {
        let leaf = format!("{name}-{leaf}");
        std::fs::write(
            dir.join(format!("{leaf}.ext")),
            format!("basicConstraints=CA:FALSE\n{ext}"),
        )
        .expect("ext");
        run(
            "openssl",
            &[
                "req",
                "-newkey",
                "rsa:2048",
                "-nodes",
                "-subj",
                "/CN=leaf",
                "-keyout",
                &format!("{leaf}.key"),
                "-out",
                &format!("{leaf}.csr"),
            ],
            dir,
        );
        run(
            "openssl",
            &[
                "x509",
                "-req",
                "-days",
                "1",
                "-in",
                &format!("{leaf}.csr"),
                "-CA",
                &format!("{ca}.pem"),
                "-CAkey",
                &format!("{ca}.key"),
                "-CAcreateserial",
                "-extfile",
                &format!("{leaf}.ext"),
                "-out",
                &format!("{leaf}.pem"),
            ],
            dir,
        );
    }
}

/// TLS in front of the engine's socket; a client certificate of `ca` is required.
async fn proxy(dir: &Path) -> String {
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_file(dir.join("a-ca.pem")).expect("ca"))
        .expect("root");
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
        Arc::new(roots),
        provider.clone(),
    )
    .build()
    .expect("verifier");
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("versions")
        .with_client_cert_verifier(verifier)
        .with_single_cert(
            vec![CertificateDer::from_pem_file(dir.join("a-server.pem")).expect("cert")],
            PrivateKeyDer::from_pem_file(dir.join("a-server.key")).expect("key"),
        )
        .expect("server");
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr").to_string();
    tokio::spawn(async move {
        loop {
            let (tcp, _) = listener.accept().await.expect("accept");
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut engine = tokio::net::UnixStream::connect(SOCKET)
                    .await
                    .expect("engine");
                let _ = tokio::io::copy_bidirectional(&mut tls, &mut engine).await;
            });
        }
    });
    addr
}

#[tokio::test(flavor = "multi_thread")]
async fn tls_rules() {
    let dir = tmp("tls");
    authority(&dir, "a");
    authority(&dir, "b");
    let addr = proxy(&dir).await;
    let client = Some((dir.join("a-client.pem"), dir.join("a-client.key")));
    let cases = [
        (
            "own CA and client certificate",
            Some("a-ca.pem"),
            client.clone(),
            false,
            true,
        ),
        ("another CA", Some("b-ca.pem"), client.clone(), false, false),
        (
            "no CA: the system store is not used",
            None,
            client.clone(),
            false,
            false,
        ),
        (
            "no client certificate",
            Some("a-ca.pem"),
            None,
            false,
            false,
        ),
        (
            "client certificate of another CA",
            Some("a-ca.pem"),
            Some((dir.join("b-client.pem"), dir.join("b-client.key"))),
            false,
            false,
        ),
        ("skip verify, no CA", None, client.clone(), true, true),
        (
            "skip verify, another CA",
            Some("b-ca.pem"),
            client,
            true,
            true,
        ),
    ];
    for (what, ca, client, skip_verify, ok) in cases {
        let tls = Tls {
            ca: ca.map(|c| dir.join(c)),
            client,
            skip_verify,
        };
        let got = Engine::connect(Endpoint::Tls(addr.clone(), tls)).await;
        let got = match got {
            Ok(engine) => engine.docker.version().await.map(drop).map_err(Into::into),
            Err(e) => Err(e),
        };
        println!(
            "{what}: {}",
            if got.is_ok() { "accepted" } else { "refused" }
        );
        assert_eq!(
            got.is_ok(),
            ok,
            "{what}: {:?}",
            got.err().map(|e| format!("{e:?}"))
        );
    }
}
