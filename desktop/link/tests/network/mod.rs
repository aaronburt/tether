use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use tether_core::{Secret, SetupKey};
use tether_relay::{Limits, Relay};
use tokio::{
    io::copy_bidirectional,
    net::{TcpListener, TcpStream},
    task::AbortHandle,
};

pub struct Network {
    pub url: String,
    pub relay: Relay,
    live: Arc<Mutex<Vec<AbortHandle>>>,
    data: PathBuf,
}

impl Network {
    pub async fn start() -> Self {
        let name: String = Secret::generate().unwrap().as_bytes()[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let data = std::env::temp_dir().join(format!("tether-link-{name}"));
        let hub = Relay::open(&data, Limits::default()).unwrap();
        let router = hub.router(None);
        let relay = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let relay_address = relay.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(relay, router).await.unwrap() });

        let front = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}/", front.local_addr().unwrap());
        let live: Arc<Mutex<Vec<AbortHandle>>> = Arc::default();
        let connections = live.clone();
        tokio::spawn(async move {
            loop {
                let (mut client, _) = front.accept().await.unwrap();
                let pipe = tokio::spawn(async move {
                    let mut server = TcpStream::connect(relay_address).await.unwrap();
                    let _ = copy_bidirectional(&mut client, &mut server).await;
                });
                connections.lock().unwrap().push(pipe.abort_handle());
            }
        });
        Self {
            url,
            relay: hub,
            live,
            data,
        }
    }

    pub fn key(&self) -> SetupKey {
        let (channel, token) = self.relay.add("").unwrap();
        SetupKey {
            relay: self.url.clone(),
            channel,
            token,
        }
    }

    pub fn cut(&self) {
        for pipe in self.live.lock().unwrap().drain(..) {
            pipe.abort();
        }
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.data);
    }
}
