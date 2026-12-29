use std::{sync::Arc, time::Duration};

use rumqttc::{AsyncClient, Event, LastWill, MqttOptions, Packet, QoS};
use tokio::sync::{Notify, mpsc};

use crate::{
    agent::Agent,
    home::{DISCOVERY, Device, Publish},
};

const RETRY: Duration = Duration::from_secs(5);
const QUEUE: usize = 256;

#[derive(Clone)]
pub struct Broker {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

pub async fn serve(broker: Broker, agent: Arc<Agent>, mut publications: mpsc::Receiver<Publish>) {
    let mut options = MqttOptions::new("tether-agent", broker.host, broker.port);
    options.set_keep_alive(Duration::from_secs(30));
    options.set_max_packet_size(256 * 1024, 256 * 1024);
    if let Some(username) = broker.username {
        options.set_credentials(username, broker.password.unwrap_or_default());
    }
    let gone = Device::agent(false);
    options.set_last_will(LastWill::new(
        gone.topic,
        gone.payload,
        QoS::AtLeastOnce,
        true,
    ));
    let (client, mut events) = AsyncClient::new(options, QUEUE);

    let connected = Arc::new(Notify::new());
    let sender = client.clone();
    let announcer = agent.clone();
    let ready = connected.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                () = ready.notified() => {
                    if let Some(device) = announcer.device() {
                        let _ = sender.subscribe(device.commands(), QoS::AtLeastOnce).await;
                    }
                    let _ = sender
                        .subscribe(format!("{DISCOVERY}/status"), QoS::AtLeastOnce)
                        .await;
                    announcer.announce();
                }
                publication = publications.recv() => {
                    let Some(publication) = publication else {
                        return;
                    };
                    if publication.topic.ends_with("/config")
                        && !publication.payload.is_empty()
                        && let Some(device) = announcer.device()
                    {
                        let _ = sender.subscribe(device.commands(), QoS::AtLeastOnce).await;
                    }
                    let _ = sender
                        .publish(
                            publication.topic,
                            QoS::AtLeastOnce,
                            publication.retain,
                            publication.payload,
                        )
                        .await;
                }
            }
        }
    });

    loop {
        match events.poll().await {
            Ok(Event::Incoming(Packet::ConnAck(_))) => {
                tracing::info!("connected to the MQTT broker");
                connected.notify_one();
            }
            Ok(Event::Incoming(Packet::Publish(message))) => {
                if message.topic == format!("{DISCOVERY}/status") {
                    if message.payload.as_ref() == b"online" {
                        agent.announce();
                    }
                } else if !message.retain {
                    agent.command(&message.topic, &message.payload);
                }
            }
            Ok(_) => {}
            Err(error) => {
                tracing::warn!(%error, "the MQTT broker is not reachable");
                tokio::time::sleep(RETRY).await;
            }
        }
    }
}
