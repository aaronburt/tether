mod network;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use futures_util::{SinkExt, StreamExt};
use network::Network;
use tether_core::{
    FILE_CHUNK, FileResult, LinkState, PhoneChannel, ScreenState, ScreenStatus, Secret, Step,
    generate_phone_keys,
};
use tether_link::{
    Extras, FileAccess, FileCommand, FileUpdate, Pairing, Timing, Update, run_with_extras,
};
use tokio::{sync::mpsc, task::JoinHandle, time::timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message as Frame};

const WAIT: Duration = Duration::from_secs(20);

type Ask = Box<dyn FnOnce(&PhoneChannel) -> Vec<Step> + Send>;

#[derive(Debug, PartialEq)]
enum Told {
    Secured,
    Saved { name: String, bytes: Vec<u8> },
    Dropped(FileResult),
    Sent(u64, FileResult),
}

struct Pocket {
    channel: Arc<PhoneChannel>,
    source: Vec<u8>,
    storage: HashMap<String, (String, Vec<u8>)>,
    told: mpsc::Sender<Told>,
}

impl Pocket {
    async fn act(&mut self, steps: Vec<Step>, frames: &mut Vec<Vec<u8>>) {
        let mut steps = std::collections::VecDeque::from(steps);
        while let Some(step) = steps.pop_front() {
            let next = match step {
                Step::Send { frame } => {
                    frames.push(frame);
                    Vec::new()
                }
                Step::Changed {
                    state: LinkState::Secured,
                } => {
                    self.told.send(Told::Secured).await.unwrap();
                    Vec::new()
                }
                Step::ReadFile {
                    token,
                    offset,
                    length,
                } => {
                    let from = offset as usize;
                    let data = self.source[from..from + length as usize].to_vec();
                    self.channel.file_read(token, offset, Some(data))
                }
                Step::FileSent { token, result } => {
                    self.told.send(Told::Sent(token, result)).await.unwrap();
                    Vec::new()
                }
                Step::CreateFile { file, name, .. } => {
                    self.storage.insert(file.clone(), (name, Vec::new()));
                    self.channel.file_created(file, None)
                }
                Step::WriteFile { file, data, .. } => {
                    self.storage.get_mut(&file).unwrap().1.extend(data);
                    self.channel.file_written(file, None)
                }
                Step::FinishFile { file } => {
                    let (name, bytes) = self.storage.remove(&file).unwrap();
                    self.told.send(Told::Saved { name, bytes }).await.unwrap();
                    self.channel.file_finished(file, None)
                }
                Step::DropFile { file, result } => {
                    self.storage.remove(&file);
                    self.told.send(Told::Dropped(result)).await.unwrap();
                    Vec::new()
                }
                _ => Vec::new(),
            };
            for step in next.into_iter().rev() {
                steps.push_front(step);
            }
        }
    }

    async fn link(&mut self, asks: &mut mpsc::Receiver<Ask>) {
        let Ok((mut socket, _)) = connect_async(self.channel.addresses().remove(0)).await else {
            return;
        };
        for step in self.channel.opened() {
            if let Step::Join { request } = step {
                let _ = socket.send(Frame::text(request)).await;
            }
        }
        loop {
            let steps = tokio::select! {
                Some(ask) = asks.recv() => ask(&self.channel),
                heard = socket.next() => match heard {
                    Some(Ok(Frame::Text(text))) => self.channel.received_text(text.to_string()),
                    Some(Ok(Frame::Binary(frame))) => self.channel.received_frame(frame.to_vec()),
                    Some(Ok(_)) => continue,
                    _ => return,
                },
            };
            if steps.contains(&Step::Reconnect) {
                return;
            }
            let mut frames = Vec::new();
            self.act(steps, &mut frames).await;
            for frame in frames {
                if socket.send(Frame::binary(frame)).await.is_err() {
                    return;
                }
            }
        }
    }
}

struct Phone {
    asks: mpsc::Sender<Ask>,
    told: mpsc::Receiver<Told>,
    task: JoinHandle<()>,
}

impl Phone {
    fn start(pairing: &Pairing, source: Vec<u8>) -> Self {
        let keys = generate_phone_keys().unwrap();
        let code = pairing.code().encode();
        let channel = PhoneChannel::new(code, keys.private_key, keys.public_key).unwrap();
        let (asks, mut asked) = mpsc::channel::<Ask>(8);
        let (told, hears) = mpsc::channel(256);
        let mut pocket = Pocket {
            channel,
            source,
            storage: HashMap::new(),
            told,
        };
        let task = tokio::spawn(async move {
            loop {
                pocket.link(&mut asked).await;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        });
        Self {
            asks,
            told: hears,
            task,
        }
    }

    async fn ask(&self, ask: impl FnOnce(&PhoneChannel) -> Vec<Step> + Send + 'static) {
        self.asks.send(Box::new(ask)).await.unwrap();
    }

    async fn next(&mut self) -> Told {
        loop {
            let told = timeout(WAIT, self.told.recv())
                .await
                .expect("the phone heard nothing")
                .unwrap();
            if told != Told::Secured {
                return told;
            }
        }
    }
}

struct Pc {
    updates: mpsc::Receiver<Update>,
    commands: mpsc::Sender<FileCommand>,
    folder: PathBuf,
    task: JoinHandle<std::convert::Infallible>,
}

impl Pc {
    fn start(pairing: Pairing) -> Self {
        let name: String = Secret::generate().unwrap().as_bytes()[..8]
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let folder = std::env::temp_dir().join(format!("tether-files-{name}"));
        std::fs::create_dir_all(folder.join("downloads")).unwrap();
        let (sender, updates) = mpsc::channel(256);
        let (commands, commanded) = mpsc::channel(8);
        let timing = Timing {
            first_retry: Duration::from_millis(50),
            longest_retry: Duration::from_millis(200),
            silence: WAIT,
        };
        let task = tokio::spawn(run_with_extras(
            pairing,
            sender,
            timing,
            mpsc::channel(1).1,
            Extras {
                files: Some(FileAccess {
                    folder: folder.join("downloads"),
                    commands: commanded,
                }),
                ..Extras::default()
            },
        ));
        Self {
            updates,
            commands,
            folder,
            task,
        }
    }

    async fn next(&mut self) -> FileUpdate {
        loop {
            let update = timeout(WAIT, self.updates.recv())
                .await
                .expect("the PC heard nothing")
                .unwrap();
            if let Update::File(update) = update {
                return update;
            }
        }
    }

    async fn allowed(&mut self, wanted: bool) {
        while self.next().await != FileUpdate::Allowed(wanted) {}
    }

    async fn ended(&mut self) -> FileUpdate {
        loop {
            let update = self.next().await;
            if matches!(
                update,
                FileUpdate::Sent { .. } | FileUpdate::Received { .. }
            ) {
                return update;
            }
        }
    }

    async fn send(&self, token: u64, path: &Path) {
        let path = path.to_owned();
        self.commands
            .send(FileCommand::Send { token, path })
            .await
            .unwrap();
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.folder.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn downloads(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.folder.join("downloads"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Pc {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn bytes(length: usize) -> Vec<u8> {
    (0..length).map(|at| (at * 7 % 253) as u8).collect()
}

async fn linked(source: Vec<u8>) -> (Network, Pc, Phone) {
    let network = Network::start().await;
    let pairing = Pairing::create(&network.key()).await.unwrap();
    let mut pc = Pc::start(pairing.clone());
    let phone = Phone::start(&pairing, source);
    pc.allowed(false).await;
    phone.ask(|channel| channel.allow_files(true)).await;
    pc.allowed(true).await;
    (network, pc, phone)
}

#[tokio::test]
async fn a_large_file_from_the_phone_survives_dropped_connections() {
    let source = bytes(FILE_CHUNK * 60 + 123);
    let (network, mut pc, mut phone) = linked(source.clone()).await;
    let size = source.len() as u64;
    phone
        .ask(move |channel| channel.send_file(1, "film.mkv".into(), size))
        .await;
    let (mut cuts, mut furthest) = (0, 0);
    let path = loop {
        match pc.next().await {
            FileUpdate::Receiving { done, name, .. } => {
                assert_eq!(name, "film.mkv");
                assert!(done >= furthest, "the transfer started again");
                furthest = done;
                if done > 0 && cuts < 2 {
                    cuts += 1;
                    network.cut();
                }
            }
            FileUpdate::Received { result, .. } => break result.unwrap(),
            _ => {}
        }
    };
    assert_eq!(cuts, 2);
    assert_eq!(std::fs::read(path).unwrap(), source);
    assert_eq!(phone.next().await, Told::Sent(1, FileResult::Saved));
    assert_eq!(pc.downloads(), ["film.mkv"]);
}

#[tokio::test]
async fn a_large_file_to_the_phone_survives_dropped_connections() {
    let (network, mut pc, mut phone) = linked(Vec::new()).await;
    let source = bytes(FILE_CHUNK * 60 + 123);
    let path = pc.file("notes.zip", &source);
    pc.send(5, &path).await;
    let (mut cuts, mut furthest) = (0, 0);
    loop {
        match pc.next().await {
            FileUpdate::Sending { token, done, size } => {
                assert_eq!((token, size), (5, source.len() as u64));
                assert!(done >= furthest, "the transfer started again");
                furthest = done;
                if done > 0 && cuts < 2 {
                    cuts += 1;
                    network.cut();
                }
            }
            FileUpdate::Sent { token, result } => {
                assert_eq!((token, result), (5, FileResult::Saved));
                break;
            }
            _ => {}
        }
    }
    assert_eq!(cuts, 2);
    assert_eq!(
        phone.next().await,
        Told::Saved {
            name: "notes.zip".into(),
            bytes: source
        }
    );
}

#[tokio::test]
async fn files_go_slowly_both_ways_while_the_screen_is_watched() {
    let source = bytes(FILE_CHUNK * 30);
    let size = source.len() as u64;
    let (_network, mut pc, mut phone) = linked(source.clone()).await;
    let live = ScreenState {
        allowed: true,
        status: ScreenStatus::Live,
        can_control: false,
        width: 720,
        height: 1600,
    };
    phone.ask(move |channel| channel.set_screen(live)).await;

    let started = Instant::now();
    phone
        .ask(move |channel| channel.send_file(1, "film.mkv".into(), size))
        .await;
    assert!(matches!(
        pc.ended().await,
        FileUpdate::Received { result: Ok(_), .. }
    ));
    assert!(started.elapsed() >= Duration::from_millis(1900));
    assert_eq!(phone.next().await, Told::Sent(1, FileResult::Saved));

    let started = Instant::now();
    let path = pc.file("notes.zip", &source);
    pc.send(5, &path).await;
    assert_eq!(
        pc.ended().await,
        FileUpdate::Sent {
            token: 5,
            result: FileResult::Saved
        }
    );
    assert!(started.elapsed() >= Duration::from_millis(1900));
}

#[tokio::test]
async fn empty_files_and_files_with_the_same_name_all_arrive() {
    let (_network, mut pc, mut phone) = linked(vec![7; 3]).await;
    for token in 0..2 {
        phone
            .ask(move |channel| channel.send_file(token, "same.txt".into(), 3))
            .await;
    }
    phone
        .ask(|channel| channel.send_file(2, "nul:.txt".into(), 0))
        .await;
    for token in 0..3 {
        assert!(matches!(
            pc.ended().await,
            FileUpdate::Received { result: Ok(_), .. }
        ));
        assert_eq!(phone.next().await, Told::Sent(token, FileResult::Saved));
    }
    assert_eq!(pc.downloads(), ["nul_.txt", "same (2).txt", "same.txt"]);

    let empty = pc.file("empty", b"");
    pc.send(1, &empty).await;
    assert_eq!(
        phone.next().await,
        Told::Saved {
            name: "empty".into(),
            bytes: Vec::new()
        }
    );
}

#[tokio::test]
async fn a_phone_with_the_switch_off_saves_nothing() {
    let (_network, mut pc, mut phone) = linked(Vec::new()).await;
    phone.ask(|channel| channel.allow_files(false)).await;
    pc.allowed(false).await;
    let path = pc.file("a.txt", b"secret");
    pc.send(1, &path).await;
    assert_eq!(
        pc.ended().await,
        FileUpdate::Sent {
            token: 1,
            result: FileResult::Off
        }
    );
    phone.ask(|channel| channel.allow_files(true)).await;
    pc.allowed(true).await;
    pc.send(2, &path).await;
    assert!(matches!(phone.next().await, Told::Saved { .. }));
}

#[tokio::test]
async fn either_side_can_cancel_and_nothing_is_left_behind() {
    let source = bytes(FILE_CHUNK * 100);
    let size = source.len() as u64;
    let (_network, mut pc, mut phone) = linked(source.clone()).await;
    for by_pc in [true, false] {
        phone
            .ask(move |channel| channel.send_file(1, "big".into(), size))
            .await;
        let file = loop {
            if let FileUpdate::Receiving { file, done, .. } = pc.next().await
                && done > 0
            {
                break file;
            }
        };
        assert_eq!(pc.downloads().len(), 1);
        if by_pc {
            pc.commands
                .send(FileCommand::CancelReceiving(file))
                .await
                .unwrap();
        } else {
            phone.ask(|channel| channel.cancel_sending(1)).await;
        }
        assert!(matches!(
            pc.ended().await,
            FileUpdate::Received {
                result: Err(FileResult::Cancelled),
                ..
            }
        ));
        assert_eq!(phone.next().await, Told::Sent(1, FileResult::Cancelled));
        assert!(pc.downloads().is_empty());
    }

    let path = pc.file("big", &source);
    pc.send(2, &path).await;
    pc.send(3, &path).await;
    while !matches!(pc.next().await, FileUpdate::Sending { done: 1.., .. }) {}
    for token in [3, 2] {
        pc.commands
            .send(FileCommand::CancelSending(token))
            .await
            .unwrap();
        assert_eq!(
            pc.ended().await,
            FileUpdate::Sent {
                token,
                result: FileResult::Cancelled
            }
        );
    }
    assert_eq!(phone.next().await, Told::Dropped(FileResult::Cancelled));
}

#[tokio::test]
async fn a_missing_file_or_a_folder_is_reported_and_the_next_one_goes_out() {
    let (_network, mut pc, mut phone) = linked(Vec::new()).await;
    let good = pc.file("good", b"ok");
    pc.send(1, &pc.folder.join("missing")).await;
    pc.send(2, &pc.folder.join("downloads")).await;
    pc.send(3, &good).await;
    for (token, result) in [
        (1, FileResult::Failed),
        (2, FileResult::Failed),
        (3, FileResult::Saved),
    ] {
        assert_eq!(pc.ended().await, FileUpdate::Sent { token, result });
    }
    assert!(matches!(phone.next().await, Told::Saved { name, .. } if name == "good"));
}

#[tokio::test]
async fn a_pc_that_cannot_write_says_so() {
    let (_network, mut pc, mut phone) = linked(vec![1]).await;
    std::fs::remove_dir_all(pc.folder.join("downloads")).unwrap();
    phone
        .ask(|channel| channel.send_file(1, "a".into(), 1))
        .await;
    assert!(matches!(
        pc.ended().await,
        FileUpdate::Received {
            result: Err(FileResult::Failed),
            ..
        }
    ));
    assert_eq!(phone.next().await, Told::Sent(1, FileResult::Failed));
}
