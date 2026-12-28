use std::{
    fs::File,
    io::Write,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use futures_util::{SinkExt, StreamExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::{accept_async, connect_async, tungstenite::Message};

struct Recorder {
    upstream: String,
    file: Mutex<File>,
    corrupt: u64,
    phone_frames: AtomicU64,
}

impl Recorder {
    fn note(&self, direction: &str, message: &Message) {
        let kind = match message {
            Message::Text(_) => "text",
            Message::Binary(_) => "binary",
            _ => return,
        };
        let hex: String = message
            .clone()
            .into_data()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let mut file = self.file.lock().expect("recording lock");
        let _ = writeln!(file, "{direction} {kind} {hex}");
    }

    fn tamper(&self, message: Message) -> Message {
        let Message::Binary(bytes) = &message else {
            return message;
        };
        if self.phone_frames.fetch_add(1, Ordering::Relaxed) + 1 != self.corrupt {
            return message;
        }
        let mut altered = bytes.to_vec();
        if let Some(last) = altered.last_mut() {
            *last ^= 1;
        }
        println!("altered one frame");
        Message::binary(altered)
    }

    async fn carry(&self, stream: TcpStream) -> Result<(), Box<dyn std::error::Error>> {
        let client = accept_async(stream).await?;
        let (server, _) = connect_async(&self.upstream).await?;
        let (mut client_out, mut client_in) = client.split();
        let (mut server_out, mut server_in) = server.split();
        let up = async {
            let mut phone = false;
            while let Some(Ok(mut message)) = client_in.next().await {
                if let Message::Text(text) = &message {
                    phone |= text.contains(r#""role":"phone""#);
                }
                self.note("up", &message);
                if phone {
                    message = self.tamper(message);
                }
                if server_out.send(message).await.is_err() {
                    break;
                }
            }
        };
        let down = async {
            while let Some(Ok(message)) = server_in.next().await {
                self.note("down", &message);
                if client_out.send(message).await.is_err() {
                    break;
                }
            }
        };
        tokio::select! { _ = up => {}, _ = down => {} }
        Ok(())
    }
}

pub async fn record(
    listen: &str,
    upstream: &str,
    file: &str,
    corrupt: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind(listen).await?;
    let recorder = Arc::new(Recorder {
        upstream: upstream.into(),
        file: Mutex::new(File::create(file)?),
        corrupt,
        phone_frames: AtomicU64::new(0),
    });
    loop {
        let (stream, _) = listener.accept().await?;
        let recorder = recorder.clone();
        tokio::spawn(async move {
            if let Err(error) = recorder.carry(stream).await {
                eprintln!("recorder: {error}");
            }
        });
    }
}
