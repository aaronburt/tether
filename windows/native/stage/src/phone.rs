use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures_util::{SinkExt, StreamExt};
use tether_core::{
    CallEntry, CallKind, CallState, ClipboardState, DndState, FindState, IncomingCall, LocationFix,
    MAX_CALLS, MAX_PHOTOS, MediaAction, MediaProgress, MediaState, MediaVolume, Notification,
    PhoneChannel, PhoneNetwork, PhoneStatus, Photo, PowerState, ReplyResult, ScreenControl,
    ScreenKey, ScreenState, ScreenStatus, Step, generate_phone_keys,
};
use tether_link::Pairing;
use tokio::{
    sync::broadcast,
    task::{JoinHandle, spawn_blocking},
    time::{MissedTickBehavior, interval, sleep},
};
use tokio_tungstenite::{connect_async, tungstenite::Message as Frame};

use crate::{pictures, sound, video};

const PICTURE_EVERY: Duration = Duration::from_millis(33);
const JPEG_EVERY: Duration = Duration::from_millis(100);
const MINUTE: i64 = 60_000;
const SCREEN: (u16, u16) = (720, 1560);
const FILE_SIZE: u64 = 3_400_000;
const SONG: MediaProgress = MediaProgress {
    session: 1,
    position: 84_000,
    duration: Some(238_000),
    live: false,
    rate: 100,
    can_seek: true,
};

#[derive(Clone, Copy)]
pub enum Cue {
    Notify,
    Call,
    CallEnds,
    File,
    Copy,
    Sound,
    SoundEnds,
    Live,
    LiveEnds,
}

pub struct Phone {
    channel: Arc<PhoneChannel>,
    notifications: Vec<Notification>,
    media: MediaState,
    volume: MediaVolume,
    progress: (MediaProgress, Instant),
    find: FindState,
    streamed: Option<u32>,
    played: usize,
    sound_alone: bool,
    typed: Words,
    copied: Words,
    loud: Words,
    position: Words,
    sent: u64,
    fresh: bool,
}

pub type Words = Arc<Mutex<String>>;

fn draw(id: u32) -> JoinHandle<Vec<u8>> {
    spawn_blocking(move || {
        let started = Instant::now();
        let (width, height) = SCREEN;
        let picture = pictures::scene(width.into(), height.into(), 60 + (id % 60) as u8);
        std::thread::sleep(JPEG_EVERY.saturating_sub(started.elapsed()));
        picture
    })
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

fn notification(key: &str, app: &str, title: &str, text: &str, minutes: i64) -> Notification {
    Notification {
        key: key.into(),
        app: app.into(),
        title: title.into(),
        text: text.into(),
        time: now() - minutes * MINUTE,
    }
}

fn notifications() -> Vec<Notification> {
    vec![
        notification(
            "bank-2",
            "Bank",
            "Sign in",
            "Your verification code is 482913. It expires in 10 minutes.",
            1,
        ),
        notification(
            "chat-1",
            "Messages",
            "Maya Chen",
            "Dinner moved to 8. Can you still pick up the cake?",
            2,
        ),
        notification(
            "chat-2",
            "Messages",
            "Climbing group",
            "Sam: who is in for Saturday morning?",
            9,
        ),
        notification(
            "mail-1",
            "Mail",
            "Your order has shipped",
            "It should arrive on Friday between 9:00 and 13:00.",
            21,
        ),
        notification(
            "calendar-1",
            "Calendar",
            "Design review",
            "In 30 minutes, Room 2",
            34,
        ),
        notification(
            "weather-1",
            "Weather",
            "",
            "Rain expected from 17:00 this afternoon",
            52,
        ),
        notification(
            "bank-1",
            "Bank",
            "Card payment",
            "12.40 at Corner Bakery",
            64 * 24,
        ),
        notification("chat-3", "Messages", "Leo", "Thanks, that worked!", 61 * 24),
    ]
}

fn calls() -> Vec<CallEntry> {
    [
        ("Maya Chen", CallKind::Incoming, 25, 312),
        ("Leo", CallKind::Missed, 90, 0),
        ("Dentist", CallKind::Outgoing, 180, 95),
        ("", CallKind::Rejected, 60 * 26, 0),
    ]
    .into_iter()
    .cycle()
    .take(MAX_CALLS)
    .enumerate()
    .map(|(index, (name, kind, minutes, duration))| CallEntry {
        key: format!("call-{index}"),
        number: format!("+1 555 01{index:02}"),
        name: name.into(),
        kind,
        time: now() - (minutes + index as i64 / 4 * 60 * 27) * MINUTE,
        duration,
    })
    .collect()
}

fn incoming() -> IncomingCall {
    IncomingCall {
        call: 1,
        number: "+1 555 0100".into(),
        name: "Maya Chen".into(),
        can_decline: true,
        can_silence: true,
        silenced: false,
    }
}

impl Phone {
    pub fn new(
        pairing: &Pairing,
        typed: Words,
        copied: Words,
        loud: Words,
        position: Words,
    ) -> Self {
        let keys = generate_phone_keys().expect("no phone keys");
        let channel = PhoneChannel::new(pairing.code().encode(), keys.private_key, keys.public_key)
            .expect("the pairing code was refused");
        let phone = Self {
            channel,
            notifications: notifications(),
            media: MediaState {
                session: 1,
                title: "Northern Lights".into(),
                artist: "The Example Band".into(),
                app: "Music".into(),
                artwork: None,
                playing: true,
                actions: vec![
                    MediaAction::Play,
                    MediaAction::Pause,
                    MediaAction::Previous,
                    MediaAction::Next,
                    MediaAction::VolumeDown,
                    MediaAction::VolumeUp,
                ],
            },
            volume: MediaVolume {
                session: 1,
                level: 9,
                max: 15,
            },
            progress: (SONG, Instant::now()),
            find: FindState {
                ring: true,
                ringing: false,
                location: true,
            },
            streamed: None,
            played: 0,
            sound_alone: false,
            typed,
            copied,
            loud,
            position,
            sent: 0,
            fresh: false,
        };
        phone.prepare();
        phone
    }

    fn prepare(&self) {
        let channel = &self.channel;
        for (app, color) in [
            ("Messages", [26, 115, 232]),
            ("Mail", [217, 48, 37]),
            ("Calendar", [24, 128, 56]),
            ("Bank", [103, 58, 183]),
            ("Music", [230, 81, 0]),
        ] {
            channel.set_icon(app.into(), pictures::icon(color));
        }
        channel.allow_replies(true);
        for item in &self.notifications {
            if item.app == "Messages" {
                channel.set_replyable(item.key.clone(), item.time, true);
            }
        }
        channel.set_calls(calls());
        channel.set_phone_status(PhoneStatus {
            name: "Stage phone".into(),
            battery: Some(76),
            power: PowerState::OnBattery,
            network: PhoneNetwork::Wifi,
        });
        channel.set_find(self.find);
        channel.set_media(Some(self.media.clone()));
        channel.set_media_volume(Some(self.volume));
        channel.set_media_progress(Some(self.progress.0));
        channel.set_media_cover(1, Some(pictures::scene(432, 432, 90)));
        channel.set_dnd(DndState {
            available: true,
            on: false,
            can_turn_off: true,
        });
        channel.set_text_receive(true);
        channel.set_call(CallState {
            available: true,
            incoming: None,
        });
        channel.set_screen(ScreenState {
            allowed: true,
            ..ScreenState::default()
        });
        channel.set_photos(true);
        channel.allow_files(true);
        channel.offer_typing(true);
        channel.allow_sound(true);
        channel.set_clipboard(ClipboardState {
            send: true,
            receive: true,
        });
    }

    fn write(&self, control: ScreenControl) {
        let mut typed = self.typed.lock().expect("typed text");
        match control {
            ScreenControl::Text { text } => typed.push_str(&text),
            ScreenControl::Key { key, count } => {
                for _ in 0..count {
                    match key {
                        ScreenKey::Backspace => drop(typed.pop()),
                        ScreenKey::Enter => typed.push('\n'),
                        ScreenKey::SelectAll => typed.clear(),
                        key => typed.push_str(&format!("<{key:?}>")),
                    }
                }
            }
            _ => {}
        }
    }

    pub async fn run(mut self, cues: broadcast::Sender<Cue>) {
        loop {
            if let Err(problem) = self.connect(cues.subscribe()).await {
                eprintln!("phone: {problem}");
            }
            sleep(Duration::from_secs(1)).await;
        }
    }

    async fn connect(
        &mut self,
        mut cues: broadcast::Receiver<Cue>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let (mut socket, _) = connect_async(self.channel.relay_url()).await?;
        socket
            .send(Frame::text(self.channel.join_request()))
            .await?;
        let mut beat = interval(PICTURE_EVERY);
        beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let mut tune = interval(sound::MESSAGE_EVERY);
        tune.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut drawing = draw(1);
        loop {
            let mut steps = tokio::select! {
                frame = socket.next() => match frame.ok_or("the relay closed the link")?? {
                    Frame::Text(text) => self.channel.received_text(text.to_string()),
                    Frame::Binary(frame) => self.channel.received_frame(frame.to_vec()),
                    _ => Vec::new(),
                },
                cue = cues.recv() => self.follow(cue?),
                _ = beat.tick(), if self.sends_video() => self.video(),
                _ = tune.tick(), if self.sends_sound() => self.sound(),
                picture = &mut drawing, if self.streamed.is_some() && !self.sends_video() => {
                    let steps = self.frame(picture?);
                    drawing = draw(self.streamed.unwrap_or_default() + 1);
                    steps
                }
            };
            while !steps.is_empty() {
                let mut answers = Vec::new();
                for step in steps {
                    match step {
                        Step::Send { frame } => socket.send(Frame::binary(frame)).await?,
                        Step::Reconnect => return Ok(()),
                        step => answers.extend(self.answer(step)),
                    }
                }
                steps = answers;
            }
        }
    }

    fn follow(&mut self, cue: Cue) -> Vec<Step> {
        match cue {
            Cue::Notify => {
                let time = now();
                let item = Notification {
                    time,
                    ..notification(
                        &format!("live-{time}"),
                        "Messages",
                        "Priya",
                        "Just landed, see you soon",
                        0,
                    )
                };
                self.notifications.push(item.clone());
                let mut steps = self.channel.notify(item.clone());
                steps.extend(self.channel.set_replyable(item.key, item.time, true));
                steps
            }
            Cue::Call => self.call(Some(incoming())),
            Cue::CallEnds => self.call(None),
            Cue::Copy => self
                .channel
                .share_clipboard("Copied on the phone\non two lines".into()),
            Cue::Sound => self.play(true),
            Cue::SoundEnds => self.play(false),
            Cue::Live => self.broadcast(true),
            Cue::LiveEnds => self.broadcast(false),
            Cue::File => {
                self.sent += 1;
                self.channel
                    .send_file(self.sent, "Garden plan.pdf".into(), FILE_SIZE)
            }
        }
    }

    fn play(&mut self, alone: bool) -> Vec<Step> {
        self.sound_alone = alone;
        let volume = (!alone).then_some(self.volume);
        let mut steps = self.channel.play_sound(alone);
        steps.extend(self.channel.set_media_volume(volume));
        steps
    }

    fn broadcast(&mut self, live: bool) -> Vec<Step> {
        self.media.title = if live {
            "Late Night Radio"
        } else {
            "Northern Lights"
        }
        .into();
        let progress = MediaProgress {
            live,
            can_seek: !live,
            duration: SONG.duration.filter(|_| !live),
            ..SONG
        };
        let hue = if live { 200 } else { 90 };
        let mut steps = self.channel.set_media(Some(self.media.clone()));
        steps.extend(self.reach(progress));
        let cover = pictures::scene(432, 432, hue);
        steps.extend(self.channel.set_media_cover(1, Some(cover)));
        steps
    }

    fn reach(&mut self, progress: MediaProgress) -> Vec<Step> {
        self.progress = (progress, Instant::now());
        self.channel.set_media_progress(Some(progress))
    }

    fn heard(&self) -> MediaProgress {
        let (progress, since) = self.progress;
        progress.after(since.elapsed().as_millis() as u64)
    }

    fn call(&self, incoming: Option<IncomingCall>) -> Vec<Step> {
        self.channel.set_call(CallState {
            available: true,
            incoming,
        })
    }

    fn sends_video(&self) -> bool {
        self.streamed.is_some() && self.channel.desktop_plays_video()
    }

    fn sends_sound(&self) -> bool {
        let with_screen = self.streamed.is_some() && self.channel.desktop_plays_sound();
        with_screen || (self.sound_alone && self.channel.desktop_hears_phone())
    }

    fn sound(&mut self) -> Vec<Step> {
        self.played += 1;
        self.channel.send_sound(sound::message(self.played))
    }

    fn video(&mut self) -> Vec<Step> {
        let Some(id) = &mut self.streamed else {
            return Vec::new();
        };
        *id += 1;
        if std::mem::take(&mut self.fresh) {
            *id = id.next_multiple_of(video::LENGTH);
        }
        let (width, height) = SCREEN;
        let (key, data) = video::picture(*id);
        self.channel
            .send_screen_video(*id, width, height, key, data.to_vec())
    }

    fn frame(&mut self, picture: Vec<u8>) -> Vec<Step> {
        let Some(id) = &mut self.streamed else {
            return Vec::new();
        };
        *id += 1;
        let (width, height) = SCREEN;
        self.channel.send_screen_frame(*id, width, height, picture)
    }

    fn ring(&mut self, ringing: bool) -> Vec<Step> {
        self.find.ringing = ringing;
        self.channel.set_find(self.find)
    }

    fn answer(&mut self, step: Step) -> Vec<Step> {
        let channel = self.channel.clone();
        match step {
            Step::PullNotifications { request } => {
                channel.active_notifications(request, Some(self.notifications.clone()))
            }
            Step::Dismiss { items } => {
                self.notifications
                    .retain(|kept| !items.iter().any(|item| item.key == kept.key));
                Vec::new()
            }
            Step::Reply { request, .. } => channel.replied(request, ReplyResult::Sent),
            Step::Ring { ring } => self.ring(ring),
            Step::Locate { request } => channel.located(
                request,
                Some(LocationFix {
                    latitude_e7: 515_007_000,
                    longitude_e7: -1_246_000,
                    accuracy: 18,
                    time: now(),
                }),
            ),
            Step::MediaControl { action, .. } => {
                match action {
                    MediaAction::Play => self.media.playing = true,
                    MediaAction::Pause => self.media.playing = false,
                    _ => {}
                }
                let rate = if self.media.playing { 100 } else { 0 };
                let mut steps = channel.set_media(Some(self.media.clone()));
                steps.extend(self.reach(MediaProgress {
                    rate,
                    ..self.heard()
                }));
                steps
            }
            Step::MediaSeek { position, .. } => {
                *self.position.lock().expect("position") = position.to_string();
                self.reach(MediaProgress {
                    position,
                    ..self.heard()
                })
            }
            Step::SetMediaVolume { level, .. } => {
                self.volume.level = level;
                *self.loud.lock().expect("volume") = level.to_string();
                channel.set_media_volume(Some(self.volume))
            }
            Step::SetDnd { on } => channel.set_dnd(DndState {
                available: true,
                on,
                can_turn_off: true,
            }),
            Step::CallControl { .. } => self.call(None),
            Step::StartScreen => {
                let (width, height) = SCREEN;
                self.streamed = Some(0);
                self.fresh = true;
                channel.set_screen(ScreenState {
                    allowed: true,
                    status: ScreenStatus::Live,
                    can_control: true,
                    width,
                    height,
                })
            }
            Step::ScreenControl { control } => {
                self.write(control);
                Vec::new()
            }
            Step::RefreshScreen => {
                self.fresh = true;
                Vec::new()
            }
            Step::StopScreen => {
                self.streamed = None;
                channel.set_screen(ScreenState {
                    allowed: true,
                    ..ScreenState::default()
                })
            }
            Step::SetClipboard { text } => {
                *self.copied.lock().expect("copied text") = text;
                Vec::new()
            }
            Step::ShowText { request, .. } => channel.text_shown(request, true),
            Step::PullPhotos { request } => channel.recent_photos(
                request,
                Some(
                    (0..MAX_PHOTOS as u64)
                        .map(|id| Photo {
                            id,
                            time: now() - id as i64 * 200 * MINUTE,
                            thumbnail: pictures::scene(256, 256, (40 + 15 * id) as u8),
                        })
                        .collect(),
                ),
            ),
            Step::ReadPhoto { request, photo } => channel.photo_data(
                request,
                Some(pictures::scene(1200, 900, (40 + 15 * photo) as u8)),
            ),
            Step::ReadFile {
                token,
                offset,
                length,
            } => channel.file_read(token, offset, Some(vec![7; length as usize])),
            Step::CreateFile { file, .. } => channel.file_created(file, None),
            Step::WriteFile { file, .. } => channel.file_written(file, None),
            Step::FinishFile { file } => channel.file_finished(file, None),
            _ => Vec::new(),
        }
    }
}
