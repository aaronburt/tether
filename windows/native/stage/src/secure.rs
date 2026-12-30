use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use axum::serve::Listener;
use rcgen::{CertifiedKey, generate_simple_self_signed};
use tether_native_engine::encryption_library;
use tokio::{
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{ServerConfig, pki_types::PrivatePkcs8KeyDer},
    server::TlsStream,
};

use crate::Problem;

const HANDSHAKE: Duration = Duration::from_secs(5);
const RETRY: Duration = Duration::from_millis(50);

pub struct Secure {
    listener: TcpListener,
    acceptor: TlsAcceptor,
}

impl Secure {
    pub fn new(listener: TcpListener) -> Result<(Self, String), Problem> {
        let CertifiedKey { cert, signing_key } =
            generate_simple_self_signed(vec!["localhost".into()])?;
        let key = PrivatePkcs8KeyDer::from(signing_key.serialize_der());
        let config = ServerConfig::builder_with_provider(encryption_library())
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(vec![cert.der().clone()], key.into())?;
        let acceptor = TlsAcceptor::from(Arc::new(config));
        Ok((Self { listener, acceptor }, cert.pem()))
    }
}

impl Listener for Secure {
    type Io = TlsStream<TcpStream>;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        loop {
            let Ok((stream, address)) = self.listener.accept().await else {
                tokio::time::sleep(RETRY).await;
                continue;
            };
            if let Ok(Ok(stream)) = timeout(HANDSHAKE, self.acceptor.accept(stream)).await {
                return (stream, address);
            }
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.listener.local_addr()
    }
}

#[cfg(test)]
mod tests {
    use tether_link::{LinkError, Pairing};
    use tether_relay::{Limits, Relay};

    use super::*;
    use crate::setup_key;

    #[tokio::test]
    async fn a_pc_pairs_over_a_secure_address_only_when_it_trusts_the_relay() {
        let data = std::env::temp_dir().join(format!("tether-secure-{}", std::process::id()));
        let relay = Relay::open(&data, Limits::default()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (secure, certificate) = Secure::new(listener).unwrap();
        let router = relay.router(None);
        tokio::spawn(async move { axum::serve(secure, router).await });
        let key = setup_key(&relay, "A PC", &format!("wss://localhost:{port}/")).unwrap();

        let stranger = Pairing::create(&key).await;
        assert!(matches!(stranger, Err(LinkError::Network(_))));

        let file = data.with_extension("pem");
        std::fs::write(&file, certificate).unwrap();
        unsafe { std::env::set_var("SSL_CERT_FILE", &file) };
        let pairing = Pairing::create(&key).await.unwrap();
        pairing.leave().await.unwrap();

        let used = Pairing::create(&key).await;
        assert!(matches!(used, Err(LinkError::Refused(_))));
        let _ = std::fs::remove_file(file);
        let _ = std::fs::remove_dir_all(data);
    }
}
