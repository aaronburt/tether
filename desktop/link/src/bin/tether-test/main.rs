mod record;

use std::{
    env, fs,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Arc,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tether_core::{
    CallAction, CallEntry, CallKind, ClipboardState, KeyPair, Message, Notification, PairingCode,
    PublicKey, Secret, SetupKey,
};
use tether_link::{
    ClipboardCommand, ClipboardUpdate, DirectPairing, Extras, FileAccess, FileCommand, FileUpdate,
    FindCommand, Pairing, PhotoCommand, PhotoUpdate, TestPhone, Timing, Update, run_direct,
    run_with_extras,
};
use tokio::{net::TcpListener, sync::mpsc};

const USAGE: &str = "usage:
  tether-test pair <setup key> <pairing file>
  tether-test direct <pairing file> <port> <address of this computer>...
  tether-test listen <pairing file> <download folder> [video]
  tether-test phone <pairing code> <phone key file> <text>
  tether-test unpair <pairing file>
  tether-test record <listen address> <relay url> <recording> <frame to alter>";

type Outcome = Result<(), Box<dyn std::error::Error>>;

const FILE_TO_SEND: &str = "tether-e2e-from-desktop.txt";
const LINES_TO_SEND: usize = 60_000;

fn hex_sha256(input: impl AsRef<[u8]>) -> String {
    Sha256::digest(input)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hash(n: &Notification) -> String {
    hex_sha256(format!("{}\0{}\0{}", n.app, n.title, n.text))
}

fn call_kind(kind: &CallKind) -> &'static str {
    match kind {
        CallKind::Incoming => "incoming",
        CallKind::Outgoing => "outgoing",
        CallKind::Missed => "missed",
        CallKind::Rejected => "rejected",
        CallKind::Blocked => "blocked",
        CallKind::Voicemail => "voicemail",
        CallKind::Other => "other",
    }
}

fn call_hash(call: &CallEntry) -> String {
    hex_sha256(format!(
        "{}\0{}\0{}\0{}\0{}",
        call.key,
        call_kind(&call.kind),
        call.number,
        call.name,
        call.duration
    ))
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Saved {
    Relay(Pairing),
    Direct(DirectPairing),
}

fn load(path: &str) -> Result<Saved, Box<dyn std::error::Error>> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn save(path: &str, pairing: &impl Serialize) -> Outcome {
    Ok(fs::write(path, serde_json::to_vec(pairing)?)?)
}

fn phone_keys(path: &str) -> Result<KeyPair, Box<dyn std::error::Error>> {
    if let Ok(bytes) = fs::read(path) {
        let (private, public): (Secret, PublicKey) = serde_json::from_slice(&bytes)?;
        return Ok(KeyPair::from_parts(private, public));
    }
    let keys = KeyPair::generate()?;
    fs::write(path, serde_json::to_vec(&(keys.private(), keys.public()))?)?;
    Ok(keys)
}

fn write_file_to_send(folder: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let content: String = (0..LINES_TO_SEND)
        .map(|line| format!("tether-secret-phrase from the desktop {line}\n"))
        .collect();
    let path = folder.join(FILE_TO_SEND);
    fs::write(&path, &content)?;
    println!("file_hash sent {} {}", content.len(), hex_sha256(&content));
    Ok(path)
}

async fn command(arguments: &[String]) -> Outcome {
    let words: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["pair", key, file] => {
            let pairing = Pairing::create(&SetupKey::parse(key)?).await?;
            save(file, &pairing)?;
            println!("{}", pairing.code().encode());
        }
        ["direct", file, port, addresses @ ..] if !addresses.is_empty() => {
            let mut pairing = DirectPairing::create(port.parse()?)?;
            for address in addresses {
                pairing
                    .addresses
                    .push(SocketAddr::new(address.parse()?, pairing.port));
            }
            save(file, &pairing)?;
            println!("{}", pairing.code().encode());
        }
        ["listen", file, folder, options @ ..] if matches!(options, [] | ["video"]) => {
            let (updates, mut received) = mpsc::channel(64);
            let downloads = Path::new(folder).join("downloads");
            fs::create_dir_all(&downloads)?;
            let (files, commands) = mpsc::channel(4);
            let extras = Extras {
                files: Some(FileAccess {
                    folder: downloads,
                    commands,
                }),
                video: !options.is_empty(),
                sound: !options.is_empty(),
                clipboard: true,
                volume: !options.is_empty(),
            };
            let refresh = mpsc::channel(1).1;
            let timing = Timing::default();
            let saved = load(file)?;
            match &saved {
                Saved::Relay(pairing) => {
                    tokio::spawn(run_with_extras(
                        pairing.clone(),
                        updates,
                        timing,
                        refresh,
                        extras,
                    ));
                }
                Saved::Direct(pairing) => {
                    let listener = TcpListener::bind(("0.0.0.0", pairing.port)).await?;
                    tokio::spawn(run_direct(
                        pairing.clone(),
                        Arc::new(listener),
                        updates,
                        timing,
                        refresh,
                        extras,
                    ));
                }
            }
            let mut file_sent = false;
            let mut finder: Option<mpsc::Sender<FindCommand>> = None;
            let (mut located, mut rung, mut stopped) = (false, false, false);
            let mut dnd_control: Option<mpsc::Sender<bool>> = None;
            let mut photo_commands: Option<mpsc::Sender<PhotoCommand>> = None;
            let (mut dnd_on_sent, mut dnd_off_sent) = (false, false);
            let mut texts: Option<mpsc::Sender<(u64, String)>> = None;
            let mut text_sent = false;
            let mut clipboard: Option<mpsc::Sender<ClipboardCommand>> = None;
            let mut clipboard_sent = false;
            let mut call_control: Option<mpsc::Sender<(u32, CallAction)>> = None;
            let mut asked = std::collections::HashSet::new();
            while let Some(update) = received.recv().await {
                match update {
                    Update::Paired(pairing) => {
                        save(file, &pairing)?;
                        println!("paired");
                    }
                    Update::DirectPaired(phone) => {
                        if let Saved::Direct(pairing) = &saved {
                            let pairing = DirectPairing {
                                phone: Some(phone),
                                ..pairing.clone()
                            };
                            save(file, &pairing)?;
                        }
                        println!("paired");
                    }
                    Update::Status(status) => println!("status: {status:?}"),
                    Update::RelayLatency(elapsed) => println!("relay latency {elapsed:?}"),
                    Update::Dismissals(_)
                    | Update::Cleared(_)
                    | Update::SyncStarted
                    | Update::SyncUnavailable
                    | Update::SyncTimedOut
                    | Update::Replies(_) => {}
                    Update::Replyable { replyable, .. } => println!("replyable {replyable}"),
                    Update::Replied { result, .. } => println!("replied {result:?}"),
                    Update::Posted(n) => {
                        println!("{}: {} | {}", n.app, n.title, n.text);
                        println!("hash {}", hash(&n));
                    }
                    Update::ActiveNotifications(notifications) => {
                        for notification in notifications {
                            println!("active {} | {}", notification.title, notification.text);
                        }
                    }
                    Update::Removed { key } => println!("removed {key}"),
                    Update::Icon { app, png } => println!("icon {app} {} bytes", png.len()),
                    Update::PhoneStatus(status) => println!(
                        "phone status battery_known={} power={:?} network={:?}",
                        status.battery.is_some(),
                        status.power,
                        status.network
                    ),
                    Update::Colors(colors) => {
                        let colors: Vec<String> =
                            colors.iter().map(|color| format!("#{color:06x}")).collect();
                        println!("colors {}", colors.join(" "));
                    }
                    Update::Finder(sender) => finder = Some(sender),
                    Update::Find(state) => {
                        println!(
                            "find ring={} ringing={} location={}",
                            state.ring, state.ringing, state.location
                        );
                        let Some(finder) = &finder else {
                            continue;
                        };
                        if state.location && !located {
                            located = true;
                            finder.send(FindCommand::Locate).await?;
                        }
                        if state.ring && !rung {
                            rung = true;
                            finder.send(FindCommand::Ring(true)).await?;
                        }
                        if state.ringing && rung && !stopped {
                            stopped = true;
                            tokio::time::sleep(Duration::from_secs(1)).await;
                            finder.send(FindCommand::Ring(false)).await?;
                        }
                    }
                    Update::MediaControl(_) | Update::VolumeControl(_) | Update::Volume(_) => {}
                    Update::Media(Some(state)) => println!("media playing={}", state.playing),
                    Update::Media(None) => println!("media cleared"),
                    Update::DndControl(sender) => dnd_control = Some(sender),
                    Update::Dnd(state) => {
                        println!(
                            "dnd available={} on={} can_turn_off={}",
                            state.available, state.on, state.can_turn_off
                        );
                        let Some(dnd) = &dnd_control else {
                            continue;
                        };
                        if state.available && !state.on && !dnd_on_sent {
                            dnd_on_sent = true;
                            dnd.send(true).await?;
                        }
                        if state.on && state.can_turn_off && dnd_on_sent && !dnd_off_sent {
                            dnd_off_sent = true;
                            tokio::time::sleep(Duration::from_secs(1)).await;
                            dnd.send(false).await?;
                        }
                    }
                    Update::Location(Some(fix)) => println!(
                        "location {:.4} {:.4}",
                        f64::from(fix.latitude_e7) / 1e7,
                        f64::from(fix.longitude_e7) / 1e7
                    ),
                    Update::Location(None) => println!("location unavailable"),
                    Update::Call(call) => {
                        println!(
                            "call {} {} {} {} | {}",
                            call_kind(&call.kind),
                            call.time,
                            call.duration,
                            call.name,
                            call.number
                        );
                        println!("call_hash {}", call_hash(&call));
                    }
                    Update::PhotoCommands(sender) => photo_commands = Some(sender),
                    Update::Photos(update) => {
                        let Some(photos) = &photo_commands else {
                            continue;
                        };
                        match update {
                            PhotoUpdate::Available(available) => {
                                println!("photos available={available}");
                                if available {
                                    photos.send(PhotoCommand::List).await?;
                                }
                            }
                            PhotoUpdate::List(Some(list)) => {
                                println!("photos listed {}", list.len());
                                if let Some(newest) = list.first() {
                                    photos.send(PhotoCommand::Fetch(newest.id)).await?;
                                }
                            }
                            PhotoUpdate::Data { bytes, .. } => {
                                println!("photo_hash {} {}", bytes.len(), hex_sha256(&bytes))
                            }
                            PhotoUpdate::List(None) => println!("photos unlisted"),
                            PhotoUpdate::Failed { .. } => println!("photo failed"),
                            PhotoUpdate::Progress { .. } => {}
                        }
                    }
                    Update::CallControl(sender) => call_control = Some(sender),
                    Update::CallState(state) => {
                        let Some(incoming) = state.incoming else {
                            println!("ringing none available={}", state.available);
                            continue;
                        };
                        println!(
                            "ringing number={} can_decline={} can_silence={} silenced={} name={}",
                            incoming.number,
                            incoming.can_decline,
                            incoming.can_silence,
                            incoming.silenced,
                            incoming.name
                        );
                        let Some(control) = &call_control else {
                            continue;
                        };
                        let action = if incoming.number.ends_with('1') {
                            CallAction::Silence
                        } else {
                            CallAction::Decline
                        };
                        if incoming.permits(incoming.call, action)
                            && asked.insert((incoming.call, action == CallAction::Silence))
                        {
                            tokio::time::sleep(Duration::from_secs(1)).await;
                            control.send((incoming.call, action)).await?;
                        }
                    }
                    Update::File(update) => match update {
                        FileUpdate::Allowed(allowed) => {
                            println!("files allowed={allowed}");
                            if allowed && !file_sent {
                                file_sent = true;
                                let path = write_file_to_send(Path::new(folder))?;
                                files.send(FileCommand::Send { token: 1, path }).await?;
                            }
                        }
                        FileUpdate::Sent { result, .. } => println!("file sent {result:?}"),
                        FileUpdate::Received {
                            result: Ok(path), ..
                        } => {
                            let content = fs::read(&path)?;
                            println!(
                                "file_hash received {} {}",
                                content.len(),
                                hex_sha256(&content)
                            );
                        }
                        FileUpdate::Received {
                            result: Err(result),
                            ..
                        } => println!("file not received {result:?}"),
                        FileUpdate::Sending { .. } | FileUpdate::Receiving { .. } => {}
                    },
                    Update::ClipboardCommands(sender) => {
                        let both_ways = ClipboardState {
                            send: true,
                            receive: true,
                        };
                        sender.send(ClipboardCommand::Allow(both_ways)).await?;
                        clipboard = Some(sender);
                    }
                    Update::Clipboard(ClipboardUpdate::Phone(state)) => {
                        println!("clipboard send={} receive={}", state.send, state.receive);
                        let Some(clipboard) = &clipboard else {
                            continue;
                        };
                        if state.receive && !clipboard_sent {
                            clipboard_sent = true;
                            let text = "tether-secret-phrase copied on the desktop".into();
                            clipboard.send(ClipboardCommand::Copied(text)).await?;
                        }
                    }
                    Update::Clipboard(ClipboardUpdate::Copied(text)) => {
                        println!("clipboard copied {text}");
                    }
                    Update::ScreenCommands(_) => {}
                    Update::ScreenTyping => println!("screen_typing"),
                    Update::ScreenVideo(video) => println!(
                        "screen_video {} {}x{} key={} {} bytes",
                        video.frame_id,
                        video.width,
                        video.height,
                        video.key,
                        video.data.len()
                    ),
                    Update::SoundAllowed(allowed) => println!("sound allowed={allowed}"),
                    Update::SoundPlaying(playing) => println!("sound playing={playing}"),
                    Update::Sound(packets) => println!("sound {} packets", packets.len()),
                    Update::TextSender(sender) => texts = Some(sender),
                    Update::TextReceive(receive) => {
                        println!("text receive={receive}");
                        let Some(texts) = &texts else {
                            continue;
                        };
                        if receive && !text_sent {
                            text_sent = true;
                            texts
                                .send((1, "https://tether-secret-phrase.example/".into()))
                                .await?;
                        }
                    }
                    Update::TextShared(text) => println!("text shared {text}"),
                    Update::TextResult { accepted, .. } => println!("text result {accepted}"),
                    Update::ScreenState(state) => println!(
                        "screen allowed={} status={:?} can_control={} size={}x{}",
                        state.allowed, state.status, state.can_control, state.width, state.height
                    ),
                    Update::ScreenFrame(frame) => println!(
                        "screen_frame {} {}x{} {} bytes",
                        frame.frame_id,
                        frame.width,
                        frame.height,
                        frame.jpeg.len()
                    ),
                }
            }
        }
        ["phone", code, key_file, text] => {
            let keys = phone_keys(key_file)?;
            let mut phone =
                TestPhone::connect(&PairingCode::parse(code)?, &keys, Duration::from_secs(15))
                    .await?;
            let message = Message::notification_posted(Notification {
                key: "tether-test".into(),
                app: "Tether test".into(),
                title: "Test notification".into(),
                text: (*text).into(),
                time: 0,
            })?;
            phone.send(&message).await?;
            phone.acknowledged().await?;
            println!("delivered");
        }
        ["record", listen, relay, file, frame] => {
            record::record(listen, relay, file, frame.parse()?).await?;
        }
        ["unpair", file] => {
            if let Saved::Relay(pairing) = load(file)? {
                pairing.leave().await?;
            }
            fs::remove_file(file)?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match command(&arguments).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
