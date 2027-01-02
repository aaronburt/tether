use std::{
    collections::{HashSet, VecDeque},
    convert::Infallible,
    sync::Arc,
    time::Duration,
};

use tether_core::{
    CALL_CONTROL, CALLS, CLIPBOARD, COLORS, CallAction, CallEntry, CallState, ClientRequest,
    DISMISS, DND, DndState, FILES, FindState, ICONS, LOCATION, LocationFix, MAX_DISMISS,
    MAX_NOTIFICATIONS, MEDIA, MEDIA_VOLUME, MediaAction, MediaState, MediaVolume, Message,
    MessageId, NAME_PREFIX, NOTIFICATION_PULL, Notification, NotificationRef, PHONE_SOUND,
    PHONE_STATUS, PHOTOS, PROTOCOL_VERSION, PendingPeer, PhoneStatus, Photo, PublicKey, REPLY,
    RING, Refusal, RelayEvent, ReplyResult, Responder, Role, SCREEN, SCREEN_CONTROL, SCREEN_SOUND,
    SCREEN_TYPING, SCREEN_VIDEO, SHARE_TEXT, ScreenState, ScreenStatus, Session,
};
use tokio::{
    net::TcpListener,
    sync::{mpsc, watch},
    time::Instant,
};

use crate::{
    LinkError, Pairing,
    clipboard::{Clipboard, ClipboardCommand, ClipboardUpdate},
    direct::{DirectPairing, Door, Visitor},
    files::{
        FILE_PACE, FILE_PACE_WHILE_WATCHING, FileAccess, FileCommand, FileUpdate, Files, Turn,
    },
    photos::{PhotoCommand, PhotoUpdate, Photos},
    screen::{IncomingChunk, Reassembler, ScreenCommand, ScreenFrame},
    socket::{Incoming, Socket},
    video::{ScreenVideo, VideoJoiner, VideoPart},
};

const REMEMBERED: usize = 1000;
const PULL_TIMEOUT: Duration = Duration::from_secs(15);
const LOCATE_TIMEOUT: Duration = Duration::from_secs(45);
const AWAITED_TEXTS: usize = 16;
const REPLY_TIMEOUT: Duration = Duration::from_secs(15);
const PENDING_REPLIES: usize = 8;
const BEAT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Connecting,
    WaitingForPhone,
    Secured,
    Offline { why: String },
    Refused(Refusal),
}

#[derive(Debug)]
pub enum Update {
    Status(Status),
    RelayLatency(Duration),
    Paired(Box<Pairing>),
    DirectPaired(PublicKey),
    Dismissals(mpsc::Sender<Vec<NotificationRef>>),
    Cleared(Vec<NotificationRef>),
    Replies(mpsc::Sender<ReplyCommand>),
    Replyable {
        key: String,
        time: i64,
        replyable: bool,
    },
    Replied {
        target: NotificationRef,
        result: Option<ReplyResult>,
    },
    Posted(Notification),
    SyncStarted,
    SyncUnavailable,
    SyncTimedOut,
    ActiveNotifications(Vec<Notification>),
    Removed {
        key: String,
    },
    Icon {
        app: String,
        png: Vec<u8>,
    },
    Call(CallEntry),
    Colors(Vec<u32>),
    PhoneStatus(PhoneStatus),
    Finder(mpsc::Sender<FindCommand>),
    Find(FindState),
    Location(Option<LocationFix>),
    MediaControl(mpsc::Sender<(u32, MediaAction)>),
    Media(Option<MediaState>),
    VolumeControl(watch::Sender<Option<(u32, u32)>>),
    Volume(Option<MediaVolume>),
    DndControl(mpsc::Sender<bool>),
    Dnd(DndState),
    CallControl(mpsc::Sender<(u32, CallAction)>),
    CallState(CallState),
    ScreenCommands(mpsc::Sender<ScreenCommand>),
    ScreenTyping,
    ScreenState(ScreenState),
    ScreenFrame(ScreenFrame),
    ScreenVideo(ScreenVideo),
    SoundAllowed(bool),
    SoundPlaying(bool),
    Sound(Vec<Vec<u8>>),
    TextSender(mpsc::Sender<(u64, String)>),
    TextReceive(bool),
    TextShared(String),
    TextResult {
        token: u64,
        accepted: bool,
    },
    PhotoCommands(mpsc::Sender<PhotoCommand>),
    Photos(PhotoUpdate),
    File(FileUpdate),
    ClipboardCommands(mpsc::Sender<ClipboardCommand>),
    Clipboard(ClipboardUpdate),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyCommand {
    pub target: NotificationRef,
    pub text: String,
}

struct PendingReply {
    id: MessageId,
    target: NotificationRef,
    deadline: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindCommand {
    Ring(bool),
    Locate,
}

#[derive(Debug, Clone)]
pub struct Timing {
    pub first_retry: Duration,
    pub longest_retry: Duration,
    pub silence: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            first_retry: Duration::from_secs(1),
            longest_retry: Duration::from_secs(60),
            silence: Duration::from_secs(60),
        }
    }
}

#[derive(Default)]
struct Seen {
    set: HashSet<MessageId>,
    order: VecDeque<MessageId>,
}

impl Seen {
    fn insert(&mut self, id: &MessageId) -> bool {
        if !self.set.insert(id.clone()) {
            return false;
        }
        self.order.push_back(id.clone());
        if self.order.len() > REMEMBERED
            && let Some(oldest) = self.order.pop_front()
        {
            self.set.remove(&oldest);
        }
        true
    }
}

enum Phone {
    Absent,
    Pending(Box<PendingPeer>),
    Secured(Box<SecuredPhone>),
}

struct NotificationPull {
    id: MessageId,
    deadline: Instant,
    items: Vec<Notification>,
    cleared: Vec<NotificationRef>,
}

struct SecuredPhone {
    session: Session,
    agreed: Vec<&'static str>,
    dismissals: mpsc::Receiver<Vec<NotificationRef>>,
    supports_pull: bool,
    supports_status: bool,
    reply_commands: mpsc::Receiver<ReplyCommand>,
    can_reply: bool,
    replying: Vec<PendingReply>,
    pull: Option<NotificationPull>,
    commands: mpsc::Receiver<FindCommand>,
    can_ring: bool,
    can_locate: bool,
    find: FindState,
    locating: Option<(MessageId, Instant)>,
    media_commands: mpsc::Receiver<(u32, MediaAction)>,
    can_media: bool,
    media: Option<MediaState>,
    volume_commands: watch::Receiver<Option<(u32, u32)>>,
    can_set_volume: bool,
    volume: Option<MediaVolume>,
    dnd_commands: mpsc::Receiver<bool>,
    can_dnd: bool,
    dnd: DndState,
    call_commands: mpsc::Receiver<(u32, CallAction)>,
    can_control_calls: bool,
    call: CallState,
    screen_commands: mpsc::Receiver<ScreenCommand>,
    can_screen: bool,
    can_control_screen: bool,
    can_type: bool,
    can_play_video: bool,
    can_play_sound: bool,
    can_hear_phone: bool,
    sound_playing: bool,
    video: VideoJoiner,
    screen: ScreenState,
    reassembler: Reassembler,
    text_commands: mpsc::Receiver<(u64, String)>,
    can_share_text: bool,
    receives_text: bool,
    texts_sent: VecDeque<(MessageId, u64)>,
    photo_commands: mpsc::Receiver<PhotoCommand>,
    can_photos: bool,
    photos: Photos,
    can_files: bool,
    clipboard_commands: mpsc::Receiver<ClipboardCommand>,
    can_clipboard: bool,
    clipboard: Clipboard,
}

fn closed<T>() -> mpsc::Receiver<T> {
    mpsc::channel(1).1
}

impl SecuredPhone {
    fn new(session: Session) -> Self {
        Self {
            session,
            agreed: Vec::new(),
            dismissals: closed(),
            supports_pull: false,
            supports_status: false,
            reply_commands: closed(),
            can_reply: false,
            replying: Vec::new(),
            pull: None,
            commands: closed(),
            can_ring: false,
            can_locate: false,
            find: FindState::default(),
            locating: None,
            media_commands: closed(),
            can_media: false,
            media: None,
            volume_commands: watch::channel(None).1,
            can_set_volume: false,
            volume: None,
            dnd_commands: closed(),
            can_dnd: false,
            dnd: DndState::default(),
            call_commands: closed(),
            can_control_calls: false,
            call: CallState::default(),
            screen_commands: closed(),
            can_screen: false,
            can_control_screen: false,
            can_type: false,
            can_play_video: false,
            can_play_sound: false,
            can_hear_phone: false,
            sound_playing: false,
            video: VideoJoiner::default(),
            screen: ScreenState::default(),
            reassembler: Reassembler::default(),
            text_commands: closed(),
            can_share_text: false,
            receives_text: false,
            texts_sent: VecDeque::new(),
            photo_commands: closed(),
            can_photos: false,
            photos: Photos::default(),
            can_files: false,
            clipboard_commands: closed(),
            can_clipboard: false,
            clipboard: Clipboard::default(),
        }
    }

    fn has(&self, feature: &str) -> bool {
        self.agreed.contains(&feature)
    }

    async fn pull_notifications(&mut self, socket: &mut Socket) -> Result<bool, LinkError> {
        if self.supports_pull
            && !self
                .pull
                .as_ref()
                .is_some_and(|pull| pull.deadline > Instant::now())
        {
            let request = Message::notifications_pull()?;
            socket.send(self.session.send(&request)?).await?;
            self.pull = Some(NotificationPull {
                id: request.id().clone(),
                deadline: Instant::now() + PULL_TIMEOUT,
                items: Vec::new(),
                cleared: Vec::new(),
            });
            return Ok(true);
        }
        Ok(false)
    }

    async fn reply(
        &mut self,
        socket: &mut Socket,
        command: ReplyCommand,
    ) -> Result<Option<Update>, LinkError> {
        let ReplyCommand { target, text } = command;
        let message = Message::notification_reply(target.key.clone(), target.time, text);
        let (Ok(message), true) = (
            message,
            self.can_reply && self.replying.len() < PENDING_REPLIES,
        ) else {
            return Ok(Some(Update::Replied {
                target,
                result: Some(ReplyResult::Failed),
            }));
        };
        socket.send(self.session.send(&message)?).await?;
        self.replying.push(PendingReply {
            id: message.id().clone(),
            target,
            deadline: Instant::now() + REPLY_TIMEOUT,
        });
        Ok(None)
    }

    async fn command(
        &mut self,
        socket: &mut Socket,
        command: FindCommand,
    ) -> Result<(), LinkError> {
        let message = match command {
            FindCommand::Ring(ring) if self.can_ring => Message::phone_ring(ring)?,
            FindCommand::Locate if self.can_locate => {
                let request = Message::phone_locate()?;
                self.locating = Some((request.id().clone(), Instant::now() + LOCATE_TIMEOUT));
                request
            }
            _ => return Ok(()),
        };
        socket.send(self.session.send(&message)?).await
    }

    async fn set_dnd(&mut self, socket: &mut Socket, on: bool) -> Result<(), LinkError> {
        if !self.can_dnd || !self.dnd.available || (!on && self.dnd.on && !self.dnd.can_turn_off) {
            return Ok(());
        }
        let message = Message::dnd_set(on)?;
        socket.send(self.session.send(&message)?).await
    }

    async fn send_text(
        &mut self,
        socket: &mut Socket,
        token: u64,
        text: String,
    ) -> Result<bool, LinkError> {
        if !self.can_share_text || !self.receives_text {
            return Ok(false);
        }
        let Ok(message) = Message::text_send(text) else {
            return Ok(false);
        };
        socket.send(self.session.send(&message)?).await?;
        self.texts_sent.push_back((message.id().clone(), token));
        if self.texts_sent.len() > AWAITED_TEXTS {
            self.texts_sent.pop_front();
        }
        Ok(true)
    }

    fn screen_is_live(&self) -> bool {
        self.screen.allowed && self.screen.status == ScreenStatus::Live
    }

    fn sends_sound(&self) -> bool {
        (self.can_play_sound && self.screen_is_live()) || self.sound_playing
    }

    async fn screen_command(
        &mut self,
        socket: &mut Socket,
        command: ScreenCommand,
    ) -> Result<(), LinkError> {
        let message = match command {
            ScreenCommand::Start if self.can_screen && self.screen.allowed => {
                Message::screen_start()?
            }
            ScreenCommand::Stop if self.can_screen => Message::screen_stop()?,
            ScreenCommand::Refresh if self.can_play_video && self.screen_is_live() => {
                Message::screen_refresh()?
            }
            ScreenCommand::Control(control)
                if self.can_control_screen
                    && self.screen.allowed
                    && self.screen.status == ScreenStatus::Live
                    && self.screen.can_control
                    && (self.can_type || !control.types())
                    && control.is_valid() =>
            {
                Message::screen_control(control)?
            }
            _ => return Ok(()),
        };
        socket.send(self.session.send(&message)?).await
    }

    async fn photo_command(
        &mut self,
        socket: &mut Socket,
        command: PhotoCommand,
    ) -> Result<(), LinkError> {
        if !self.can_photos {
            return Ok(());
        }
        if let Some(message) = self.photos.command(command, Instant::now())? {
            socket.send(self.session.send(&message)?).await?;
        }
        Ok(())
    }

    fn accepts(&self, id: &MessageId) -> bool {
        self.pull
            .as_ref()
            .is_some_and(|pull| &pull.id == id && pull.deadline > Instant::now())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Kind {
    Pc { video: bool, sound: bool },
    Service(String),
}

impl Kind {
    fn lacks(&self, feature: &str) -> bool {
        match (self, feature) {
            (Self::Pc { video, .. }, SCREEN_VIDEO) => !video,
            (Self::Pc { video, sound }, SCREEN_SOUND) => !(*video && *sound),
            (Self::Pc { sound, .. }, PHONE_SOUND) => !sound,
            _ => false,
        }
    }

    fn wants(&self) -> &'static [&'static str] {
        match self {
            Self::Pc { .. } => &[
                ICONS,
                CALLS,
                COLORS,
                PHONE_STATUS,
                MEDIA,
                DISMISS,
                NOTIFICATION_PULL,
                REPLY,
                RING,
                LOCATION,
                DND,
                SCREEN,
                SCREEN_CONTROL,
                SHARE_TEXT,
                PHOTOS,
                CALL_CONTROL,
                SCREEN_VIDEO,
                FILES,
                SCREEN_TYPING,
                SCREEN_SOUND,
                CLIPBOARD,
                PHONE_SOUND,
                MEDIA_VOLUME,
            ],
            Self::Service(_) => &[CALLS, PHONE_STATUS, RING, LOCATION, DND],
        }
    }
}

#[derive(Default)]
struct RelayProbe {
    sequence: u64,
    sent: Option<Instant>,
    pending: bool,
}

impl RelayProbe {
    fn start(&mut self, now: Instant) -> Option<u64> {
        if self
            .sent
            .is_some_and(|sent| now.duration_since(sent) < Duration::from_secs(15))
        {
            return None;
        }
        self.sequence = self.sequence.wrapping_add(1);
        self.sent = Some(now);
        self.pending = true;
        Some(self.sequence)
    }

    fn reply(&mut self, sequence: u64, now: Instant) -> Option<Duration> {
        if !self.pending || sequence != self.sequence {
            return None;
        }
        self.pending = false;
        Some(now.duration_since(self.sent?))
    }
}

enum Place {
    Relay(Box<Pairing>),
    Direct { known: bool, door: Door },
}

impl Place {
    fn met(&mut self, key: PublicKey) -> Option<Update> {
        match self {
            Self::Relay(pairing) if pairing.phone.is_none() => {
                pairing.phone = Some(key);
                Some(Update::Paired(pairing.clone()))
            }
            Self::Direct { known, .. } if !*known => {
                *known = true;
                Some(Update::DirectPaired(key))
            }
            _ => None,
        }
    }

    async fn visitor(&mut self) -> Visitor {
        match self {
            Self::Relay(_) => std::future::pending().await,
            Self::Direct { door, .. } => door.visitor().await,
        }
    }
}

struct Desktop {
    kind: Kind,
    place: Place,
    waiting: Option<Visitor>,
    updates: mpsc::Sender<Update>,
    timing: Timing,
    seen: Seen,
    refresh: mpsc::Receiver<()>,
    files: Option<Files>,
    file_commands: mpsc::Receiver<FileCommand>,
    clipboard: bool,
    volume: bool,
}

async fn expiry(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => tokio::time::sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

pub async fn run(pairing: Pairing, updates: mpsc::Sender<Update>, timing: Timing) -> Infallible {
    run_with_notification_refresh(pairing, updates, timing, mpsc::channel(1).1).await
}

pub async fn run_with_notification_refresh(
    pairing: Pairing,
    updates: mpsc::Sender<Update>,
    timing: Timing,
    refresh: mpsc::Receiver<()>,
) -> Infallible {
    run_with_extras(pairing, updates, timing, refresh, Extras::default()).await
}

#[derive(Default)]
pub struct Extras {
    pub files: Option<FileAccess>,
    pub video: bool,
    pub sound: bool,
    pub clipboard: bool,
    pub volume: bool,
}

pub async fn run_with_extras(
    pairing: Pairing,
    updates: mpsc::Sender<Update>,
    timing: Timing,
    refresh: mpsc::Receiver<()>,
    extras: Extras,
) -> Infallible {
    let kind = Kind::Pc {
        video: extras.video,
        sound: extras.sound,
    };
    drive(kind, pairing, updates, timing, refresh, extras).await
}

pub async fn run_service(
    name: &str,
    pairing: Pairing,
    updates: mpsc::Sender<Update>,
    timing: Timing,
) -> Infallible {
    drive(
        Kind::Service(name.to_owned()),
        pairing,
        updates,
        timing,
        closed(),
        Extras::default(),
    )
    .await
}

pub async fn run_direct(
    pairing: DirectPairing,
    listener: Arc<TcpListener>,
    updates: mpsc::Sender<Update>,
    timing: Timing,
    refresh: mpsc::Receiver<()>,
    extras: Extras,
) -> Infallible {
    let kind = Kind::Pc {
        video: extras.video,
        sound: extras.sound,
    };
    let place = Place::Direct {
        known: pairing.phone.is_some(),
        door: Door::open(pairing, listener),
    };
    let mut desktop = Desktop::new(kind, place, updates, timing, refresh, extras);
    loop {
        desktop.tell(Update::Status(Status::WaitingForPhone)).await;
        let visitor = match desktop.waiting.take() {
            Some(visitor) => visitor,
            None => desktop.place.visitor().await,
        };
        let Err(_) = desktop.welcome(visitor).await;
        desktop.pause_files();
    }
}

async fn drive(
    kind: Kind,
    pairing: Pairing,
    updates: mpsc::Sender<Update>,
    timing: Timing,
    refresh: mpsc::Receiver<()>,
    extras: Extras,
) -> Infallible {
    let place = Place::Relay(Box::new(pairing));
    let mut desktop = Desktop::new(kind, place, updates, timing, refresh, extras);
    let mut wait = desktop.timing.first_retry;
    loop {
        desktop.tell(Update::Status(Status::Connecting)).await;
        let mut joined = false;
        let Err(error) = desktop.connection(&mut joined).await;
        desktop.pause_files();
        if joined {
            wait = desktop.timing.first_retry;
        }
        let status = match error {
            LinkError::Refused(
                reason @ (Refusal::Refused | Refusal::Version | Refusal::Replaced),
            ) => {
                wait = desktop.timing.longest_retry;
                Status::Refused(reason)
            }
            other => Status::Offline {
                why: other.to_string(),
            },
        };
        desktop.tell(Update::Status(status)).await;
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(desktop.timing.longest_retry);
    }
}

impl Desktop {
    fn new(
        kind: Kind,
        place: Place,
        updates: mpsc::Sender<Update>,
        timing: Timing,
        refresh: mpsc::Receiver<()>,
        extras: Extras,
    ) -> Self {
        let (files, file_commands) = match extras.files {
            Some(FileAccess { folder, commands }) => (Some(Files::new(folder)), commands),
            None => (None, closed()),
        };
        Self {
            kind,
            place,
            waiting: None,
            updates,
            timing,
            seen: Seen::default(),
            refresh,
            files,
            file_commands,
            clipboard: extras.clipboard,
            volume: extras.volume,
        }
    }

    async fn tell(&self, update: Update) {
        let _ = self.updates.send(update).await;
    }

    fn pause_files(&mut self) {
        if let Some(files) = &mut self.files {
            files.disconnected();
        }
    }

    async fn take_turn(
        &self,
        socket: &mut Socket,
        phone: &mut SecuredPhone,
        turn: Turn,
    ) -> Result<(), LinkError> {
        for message in &turn.messages {
            socket.send(phone.session.send(message)?).await?;
        }
        for update in turn.updates {
            self.tell(Update::File(update)).await;
        }
        Ok(())
    }

    async fn file_message(
        &mut self,
        socket: &mut Socket,
        phone: &mut SecuredPhone,
        message: Message,
    ) -> Result<(), LinkError> {
        let Some(files) = self.files.as_mut().filter(|_| phone.can_files) else {
            return Ok(());
        };
        let pace = if phone.screen_is_live() {
            FILE_PACE_WHILE_WATCHING
        } else {
            FILE_PACE
        };
        let turn = files.receive(message, pace, Instant::now()).await?;
        self.take_turn(socket, phone, turn).await
    }

    async fn connection(&mut self, joined: &mut bool) -> Result<Infallible, LinkError> {
        let Place::Relay(pairing) = &self.place else {
            return Err(LinkError::Protocol);
        };
        let request = ClientRequest::Join {
            version: PROTOCOL_VERSION,
            role: Role::Desktop,
            channel: pairing.channel,
            token: pairing.token.clone(),
        };
        let mut socket = Socket::open(&pairing.relay, &request).await?;
        if !matches!(socket.event().await?, RelayEvent::Joined { .. }) {
            return Err(LinkError::Protocol);
        }
        *joined = true;
        self.tell(Update::Status(Status::WaitingForPhone)).await;

        self.serve(socket, Phone::Absent).await
    }

    async fn welcome(&mut self, visitor: Visitor) -> Result<Infallible, LinkError> {
        let Visitor {
            mut socket,
            session,
            key,
            hello,
        } = visitor;
        let phone = self.secured(&mut socket, session, key, hello).await?;
        self.serve(socket, phone).await
    }

    async fn serve(
        &mut self,
        mut socket: Socket,
        mut phone: Phone,
    ) -> Result<Infallible, LinkError> {
        let mut probe = RelayProbe::default();
        if matches!(self.kind, Kind::Pc { .. })
            && let Some(id) = probe.start(Instant::now())
        {
            socket.ping(id).await?;
        }
        let mut beat = matches!(self.place, Place::Direct { .. }).then(|| Instant::now() + BEAT);
        loop {
            let incoming = match &mut phone {
                Phone::Secured(phone) => tokio::select! {
                    incoming = socket.next(self.timing.silence) => incoming?,
                    visitor = self.place.visitor() => {
                        self.waiting = Some(visitor);
                        return Err(LinkError::Refused(Refusal::Replaced));
                    }
                    () = expiry(beat) => {
                        beat = Some(Instant::now() + BEAT);
                        if let Some(id) = probe.start(Instant::now()) {
                            socket.ping(id).await?;
                        }
                        continue;
                    }
                    Some(items) = phone.dismissals.recv() => {
                        for batch in items.chunks(MAX_DISMISS) {
                            let message = Message::dismiss(batch.to_vec())?;
                            socket.send(phone.session.send(&message)?).await?;
                        }
                        if let Some(pull) = &mut phone.pull
                            && pull.deadline > Instant::now()
                        {
                            pull.cleared.extend(items.iter().cloned());
                        }
                        self.tell(Update::Cleared(items)).await;
                        continue;
                    }
                    Some(command) = phone.reply_commands.recv() => {
                        if let Some(update) = phone.reply(&mut socket, command).await? {
                            self.tell(update).await;
                        }
                        continue;
                    }
                    () = expiry(phone.replying.first().map(|reply| reply.deadline)) => {
                        let reply = phone.replying.remove(0);
                        self.tell(Update::Replied { target: reply.target, result: None }).await;
                        continue;
                    }
                    Some(()) = self.refresh.recv() => {
                        if phone.pull_notifications(&mut socket).await? {
                            self.tell(Update::SyncStarted).await;
                        }
                        continue;
                    }
                    Some(command) = phone.commands.recv() => {
                        phone.command(&mut socket, command).await?;
                        continue;
                    }
                    Some((session, action)) = phone.media_commands.recv() => {
                        if phone.media.as_ref().is_some_and(|m| m.permits(session, action)) {
                            let message = Message::media_control(session, action)?;
                            socket.send(phone.session.send(&message)?).await?;
                        }
                        continue;
                    }
                    Ok(()) = phone.volume_commands.changed() => {
                        let wanted = *phone.volume_commands.borrow_and_update();
                        if let Some((session, level)) = wanted
                            && phone.volume.is_some_and(|volume| volume.permits(session, level))
                        {
                            let message = Message::media_set_volume(session, level)?;
                            socket.send(phone.session.send(&message)?).await?;
                        }
                        continue;
                    }
                    Some(on) = phone.dnd_commands.recv() => {
                        phone.set_dnd(&mut socket, on).await?;
                        continue;
                    }
                    Some((call, action)) = phone.call_commands.recv() => {
                        if phone.call.permits(call, action) {
                            let message = Message::call_control(call, action)?;
                            socket.send(phone.session.send(&message)?).await?;
                        }
                        continue;
                    }
                    Some(command) = phone.screen_commands.recv() => {
                        phone.screen_command(&mut socket, command).await?;
                        continue;
                    }
                    Some((token, text)) = phone.text_commands.recv() => {
                        if !phone.send_text(&mut socket, token, text).await? {
                            self.tell(Update::TextResult { token, accepted: false }).await;
                        }
                        continue;
                    }
                    Some(command) = phone.photo_commands.recv() => {
                        phone.photo_command(&mut socket, command).await?;
                        continue;
                    }
                    Some(command) = phone.clipboard_commands.recv() => {
                        if let Some(message) = phone.clipboard.command(command)? {
                            socket.send(phone.session.send(&message)?).await?;
                        }
                        continue;
                    }
                    () = expiry(phone.photos.deadline()) => {
                        let (message, updates) = phone.photos.expire(Instant::now())?;
                        if let Some(message) = message {
                            socket.send(phone.session.send(&message)?).await?;
                        }
                        for update in updates {
                            self.tell(Update::Photos(update)).await;
                        }
                        continue;
                    }
                    Some(command) = self.file_commands.recv() => {
                        match self.files.as_mut().filter(|_| phone.can_files) {
                            Some(files) => {
                                let turn = files.command(command, Instant::now()).await?;
                                self.take_turn(&mut socket, phone, turn).await?;
                            }
                            None => {
                                if let Some(update) = Files::refuse(&command) {
                                    self.tell(Update::File(update)).await;
                                }
                            }
                        }
                        continue;
                    }
                    () = expiry(self.files.as_ref().and_then(Files::deadline)) => {
                        if let Some(files) = &mut self.files {
                            let turn = files.expire(Instant::now()).await?;
                            self.take_turn(&mut socket, phone, turn).await?;
                        }
                        continue;
                    }
                    () = expiry(phone.pull.as_ref().map(|pull| pull.deadline)) => {
                        phone.pull = None;
                        self.tell(Update::SyncTimedOut).await;
                        continue;
                    }
                    () = expiry(phone.locating.as_ref().map(|(_, deadline)| *deadline)) => {
                        phone.locating = None;
                        self.tell(Update::Location(None)).await;
                        continue;
                    }
                },
                _ => socket.next(self.timing.silence).await?,
            };
            match incoming {
                Incoming::Event(RelayEvent::Peer { .. }) => {
                    phone = Phone::Absent;
                    self.pause_files();
                    self.tell(Update::Status(Status::WaitingForPhone)).await;
                }
                Incoming::Event(_) => return Err(LinkError::Protocol),
                Incoming::Ping => {
                    if matches!(self.kind, Kind::Pc { .. })
                        && let Some(id) = probe.start(Instant::now())
                    {
                        socket.ping(id).await?;
                    }
                }
                Incoming::Pong(id) => {
                    if let Some(latency) = probe.reply(id, Instant::now()) {
                        self.tell(Update::RelayLatency(latency)).await;
                    }
                }
                Incoming::Alive => {}
                Incoming::Frame(frame) => {
                    phone = self.frame(&mut socket, phone, &frame).await?;
                }
            }
        }
    }

    async fn agree(
        &mut self,
        socket: &mut Socket,
        phone: &mut SecuredPhone,
        offered: &[String],
    ) -> Result<(), LinkError> {
        let added: Vec<&'static str> = self
            .kind
            .wants()
            .iter()
            .copied()
            .filter(|feature| !self.kind.lacks(feature))
            .filter(|feature| offered.iter().any(|name| name == feature) && !phone.has(feature))
            .filter(|feature| *feature != FILES || self.files.is_some())
            .filter(|feature| *feature != CLIPBOARD || self.clipboard)
            .filter(|feature| *feature != MEDIA_VOLUME || self.volume)
            .collect();
        let mut welcome: Vec<String> = added.iter().copied().map(String::from).collect();
        if let Kind::Service(name) = &self.kind
            && phone.agreed.is_empty()
        {
            welcome.push(format!("{NAME_PREFIX}{name}"));
        }
        if welcome.is_empty() {
            return Ok(());
        }
        socket
            .send(phone.session.send(&Message::welcome(welcome)?)?)
            .await?;
        phone.agreed.extend(&added);
        let adds = |feature: &str| added.contains(&feature);

        phone.supports_status = phone.has(PHONE_STATUS);
        phone.supports_pull = phone.has(NOTIFICATION_PULL);
        phone.can_reply = phone.has(REPLY);
        phone.can_ring = phone.has(RING);
        phone.can_locate = phone.has(LOCATION);
        phone.can_media = phone.has(MEDIA);
        phone.can_set_volume = phone.can_media && phone.has(MEDIA_VOLUME);
        phone.can_dnd = phone.has(DND);
        phone.can_photos = phone.has(PHOTOS);
        phone.can_control_calls = phone.has(CALL_CONTROL);
        phone.can_screen = phone.has(SCREEN);
        phone.can_control_screen = phone.can_screen && phone.has(SCREEN_CONTROL);
        phone.can_type = phone.can_control_screen && phone.has(SCREEN_TYPING);
        phone.can_play_video = phone.can_screen && phone.has(SCREEN_VIDEO);
        phone.can_play_sound = phone.can_play_video && phone.has(SCREEN_SOUND);
        phone.can_hear_phone = phone.has(PHONE_SOUND);
        phone.can_share_text = phone.has(SHARE_TEXT);
        phone.can_files = phone.has(FILES);
        phone.can_clipboard = phone.has(CLIPBOARD);

        if adds(DISMISS) {
            let (sender, receiver) = mpsc::channel(1);
            phone.dismissals = receiver;
            self.tell(Update::Dismissals(sender)).await;
        }
        if adds(REPLY) {
            let (sender, receiver) = mpsc::channel(PENDING_REPLIES);
            phone.reply_commands = receiver;
            self.tell(Update::Replies(sender)).await;
        }
        if adds(RING) || adds(LOCATION) {
            let (sender, receiver) = mpsc::channel(8);
            phone.commands = receiver;
            self.tell(Update::Finder(sender)).await;
        }
        if adds(MEDIA) {
            let (sender, receiver) = mpsc::channel(8);
            phone.media_commands = receiver;
            self.tell(Update::MediaControl(sender)).await;
        }
        if adds(MEDIA_VOLUME) && phone.can_set_volume {
            let (sender, receiver) = watch::channel(None);
            phone.volume_commands = receiver;
            self.tell(Update::VolumeControl(sender)).await;
        }
        if adds(DND) {
            let (sender, receiver) = mpsc::channel(8);
            phone.dnd_commands = receiver;
            self.tell(Update::DndControl(sender)).await;
        }
        if adds(PHOTOS) {
            let (sender, receiver) = mpsc::channel(8);
            phone.photo_commands = receiver;
            self.tell(Update::PhotoCommands(sender)).await;
        }
        if adds(CALL_CONTROL) {
            let (sender, receiver) = mpsc::channel(8);
            phone.call_commands = receiver;
            self.tell(Update::CallControl(sender)).await;
        }
        if adds(SCREEN) {
            let (sender, receiver) = mpsc::channel(16);
            phone.screen_commands = receiver;
            self.tell(Update::ScreenCommands(sender)).await;
        }
        if adds(SCREEN_TYPING) && phone.can_type {
            self.tell(Update::ScreenTyping).await;
        }
        if adds(SHARE_TEXT) {
            let (sender, receiver) = mpsc::channel(8);
            phone.text_commands = receiver;
            self.tell(Update::TextSender(sender)).await;
        }
        if adds(CLIPBOARD) {
            let (sender, receiver) = mpsc::channel(8);
            phone.clipboard_commands = receiver;
            self.tell(Update::ClipboardCommands(sender)).await;
        }
        if adds(FILES)
            && let Some(files) = &mut self.files
        {
            let turn = files.connected(Instant::now()).await?;
            self.take_turn(socket, phone, turn).await?;
        }
        Ok(())
    }

    async fn secured(
        &mut self,
        socket: &mut Socket,
        session: Session,
        key: PublicKey,
        hello: Message,
    ) -> Result<Phone, LinkError> {
        let mut phone = Box::new(SecuredPhone::new(session));
        if let Message::Hello { features, .. } = hello {
            self.agree(socket, &mut phone, &features).await?;
        }
        if let Some(update) = self.place.met(key) {
            self.tell(update).await;
        }
        if phone.pull_notifications(socket).await? {
            self.tell(Update::SyncStarted).await;
        }
        self.tell(Update::Status(Status::Secured)).await;
        Ok(Phone::Secured(phone))
    }

    async fn frame(
        &mut self,
        socket: &mut Socket,
        phone: Phone,
        frame: &[u8],
    ) -> Result<Phone, LinkError> {
        match phone {
            Phone::Absent => {
                let Place::Relay(pairing) = &self.place else {
                    return Err(LinkError::Protocol);
                };
                let accepted = Responder::accept(
                    &pairing.keys(),
                    &pairing.psk,
                    &pairing.channel,
                    pairing.phone.as_ref(),
                    frame,
                );
                let Ok((pending, reply)) = accepted else {
                    return Ok(Phone::Absent);
                };
                socket.send(reply).await?;
                Ok(Phone::Pending(Box::new(pending)))
            }
            Phone::Pending(pending) => {
                let (session, key, hello) = pending.confirm(frame)?;
                self.secured(socket, session, key, hello).await
            }
            Phone::Secured(mut phone) => {
                let message = phone.session.receive(frame)?;
                let message = match message {
                    Message::Hello { features, .. } => {
                        let could_pull = phone.supports_pull;
                        self.agree(socket, &mut phone, &features).await?;
                        if !could_pull && phone.pull_notifications(socket).await? {
                            self.tell(Update::SyncStarted).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::NotificationsItem {
                        of, notification, ..
                    } => {
                        if phone.accepts(&of)
                            && let Some(pull) = &mut phone.pull
                        {
                            if pull.items.len() == MAX_NOTIFICATIONS {
                                return Err(LinkError::Protocol);
                            }
                            pull.items.push(notification);
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::NotificationsComplete { of, available, .. } => {
                        if phone.accepts(&of)
                            && let Some(mut pull) = phone.pull.take()
                        {
                            if !available {
                                self.tell(Update::SyncUnavailable).await;
                                return Ok(Phone::Secured(phone));
                            }
                            pull.items.retain(|item| {
                                !pull.cleared.iter().any(|cleared| cleared.matches(item))
                            });
                            self.tell(Update::ActiveNotifications(pull.items)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::NotificationReplyable {
                        key,
                        time,
                        replyable,
                        ..
                    } => {
                        if phone.can_reply {
                            self.tell(Update::Replyable {
                                key,
                                time,
                                replyable,
                            })
                            .await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::NotificationReplied { of, result, .. } => {
                        if let Some(index) = phone.replying.iter().position(|reply| reply.id == of)
                        {
                            let target = phone.replying.remove(index).target;
                            self.tell(Update::Replied {
                                target,
                                result: Some(result),
                            })
                            .await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::PhoneLocation { of, fix, .. } => {
                        if phone.locating.as_ref().is_some_and(|(id, _)| id == &of) {
                            phone.locating = None;
                            self.tell(Update::Location(fix)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::PhoneStatus { status, .. } => {
                        if phone.supports_status {
                            self.tell(Update::PhoneStatus(status)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::PhoneFind {
                        ring,
                        ringing,
                        location,
                        ..
                    } => {
                        let found = FindState {
                            ring: ring && phone.can_ring,
                            ringing: ringing && phone.can_ring,
                            location: location && phone.can_locate,
                        };
                        if phone.find != found {
                            phone.find = found;
                            self.tell(Update::Find(found)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::MediaState { state, .. } => {
                        if phone.can_media && phone.media != state {
                            phone.media = state.clone();
                            self.tell(Update::Media(state)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::MediaVolume { volume, .. } => {
                        if phone.can_set_volume && phone.volume != volume {
                            phone.volume = volume;
                            self.tell(Update::Volume(volume)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::DndState {
                        available,
                        on,
                        can_turn_off,
                        ..
                    } => {
                        let state = DndState {
                            available: available && phone.can_dnd,
                            on: on && phone.can_dnd,
                            can_turn_off: can_turn_off && phone.can_dnd,
                        };
                        if phone.dnd != state {
                            phone.dnd = state;
                            self.tell(Update::Dnd(state)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::CallState { state, .. } => {
                        if phone.can_control_calls && phone.call != state {
                            phone.call = state.clone();
                            self.tell(Update::CallState(state)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::ScreenState {
                        allowed,
                        status,
                        can_control,
                        width,
                        height,
                        ..
                    } => {
                        if phone.can_screen {
                            let state = ScreenState {
                                allowed,
                                status,
                                can_control: can_control
                                    && phone.can_control_screen
                                    && allowed
                                    && status == ScreenStatus::Live,
                                width,
                                height,
                            };
                            if state.status != ScreenStatus::Live {
                                phone.reassembler.reset();
                                phone.video.reset();
                            }
                            if phone.screen != state {
                                phone.screen = state;
                                self.tell(Update::ScreenState(state)).await;
                            }
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::ScreenFrame {
                        frame_id,
                        chunk,
                        total,
                        width,
                        height,
                        data,
                        ..
                    } => {
                        if phone.can_screen
                            && phone.screen.allowed
                            && phone.screen.status == ScreenStatus::Live
                            && let Some(assembled) = phone.reassembler.push(
                                IncomingChunk {
                                    frame_id,
                                    chunk,
                                    total,
                                    width,
                                    height,
                                    data: &data,
                                },
                                std::time::Instant::now(),
                            )
                        {
                            self.tell(Update::ScreenFrame(assembled)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::ScreenVideo {
                        frame_id,
                        chunk,
                        total,
                        width,
                        height,
                        key,
                        data,
                        ..
                    } => {
                        if !phone.can_play_video || !phone.screen_is_live() {
                            return Ok(Phone::Secured(phone));
                        }
                        let joined = phone.video.push(VideoPart {
                            frame_id,
                            chunk,
                            total,
                            width,
                            height,
                            key,
                            data: &data,
                        });
                        if chunk + 1 == total {
                            let seen = Message::screen_seen(frame_id)?;
                            socket.send(phone.session.send(&seen)?).await?;
                        }
                        if phone.video.wants_refresh(std::time::Instant::now()) {
                            let refresh = Message::screen_refresh()?;
                            socket.send(phone.session.send(&refresh)?).await?;
                        }
                        if let Some(video) = joined {
                            self.tell(Update::ScreenVideo(video)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::SoundState { allowed, .. } => {
                        if phone.can_play_sound {
                            self.tell(Update::SoundAllowed(allowed)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::SoundPlaying { playing, .. } => {
                        if phone.can_hear_phone && phone.sound_playing != playing {
                            phone.sound_playing = playing;
                            self.tell(Update::SoundPlaying(playing)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::SoundPackets { packets, .. } => {
                        if phone.sends_sound() {
                            let sound = packets
                                .iter()
                                .filter_map(|packet| Message::sound_packet_bytes(packet))
                                .collect();
                            self.tell(Update::Sound(sound)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::TextState { receive, .. } => {
                        if phone.can_share_text && phone.receives_text != receive {
                            phone.receives_text = receive;
                            self.tell(Update::TextReceive(receive)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::TextReceived { of, accepted, .. } => {
                        let sent = phone.texts_sent.iter().position(|(id, _)| *id == of);
                        if let Some((_, token)) = sent.and_then(|at| phone.texts_sent.remove(at)) {
                            self.tell(Update::TextResult { token, accepted }).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::PhotosState { available, .. } => {
                        if phone.can_photos {
                            let update = phone.photos.state(available);
                            self.tell(Update::Photos(update)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::PhotosItem {
                        of,
                        photo,
                        time,
                        thumbnail,
                        ..
                    } => {
                        if let Some(thumbnail) = Message::thumbnail_bytes(&thumbnail) {
                            let photo = Photo {
                                id: photo,
                                time,
                                thumbnail,
                            };
                            phone
                                .photos
                                .item(&of, photo)
                                .map_err(|_| LinkError::Protocol)?;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::PhotosComplete { of, available, .. } => {
                        if let Some(update) = phone.photos.complete(&of, available) {
                            self.tell(Update::Photos(update)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::PhotosChunk {
                        of,
                        chunk,
                        total,
                        data,
                        ..
                    } => {
                        if let Some(data) = Message::photo_chunk_bytes(&data)
                            && let Some(update) =
                                phone.photos.chunk(&of, chunk, total, &data, Instant::now())
                        {
                            self.tell(Update::Photos(update)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    Message::PhotosFailed { of, .. } => {
                        if let Some(update) = phone.photos.failed(&of) {
                            self.tell(Update::Photos(update)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    message @ (Message::FileState { .. }
                    | Message::FileOffer { .. }
                    | Message::FileGet { .. }
                    | Message::FileChunk { .. }
                    | Message::FileDigest { .. }
                    | Message::FileEnd { .. }) => {
                        self.file_message(socket, &mut phone, message).await?;
                        return Ok(Phone::Secured(phone));
                    }
                    message @ (Message::ClipboardState { .. } | Message::ClipboardText { .. }) => {
                        if phone.can_clipboard
                            && let Some(update) = phone.clipboard.receive(message)
                        {
                            self.tell(Update::Clipboard(update)).await;
                        }
                        return Ok(Phone::Secured(phone));
                    }
                    other => other,
                };
                let id = message.id().clone();
                let fresh = self.seen.insert(&id);
                match message {
                    Message::NotificationPosted {
                        key,
                        app,
                        title,
                        text,
                        time,
                        ..
                    } if fresh => {
                        let notification = Notification {
                            key,
                            app,
                            title,
                            text,
                            time,
                        };
                        self.tell(Update::Posted(notification)).await;
                    }
                    Message::NotificationRemoved { key, .. } if fresh => {
                        self.tell(Update::Removed { key }).await;
                    }
                    Message::AppIcon { app, png, .. } if fresh => {
                        if let Some(png) = Message::icon_bytes(&png) {
                            self.tell(Update::Icon { app, png }).await;
                        }
                    }
                    Message::CallLogged {
                        key,
                        number,
                        name,
                        kind,
                        time,
                        duration,
                        ..
                    } if fresh => {
                        self.tell(Update::Call(CallEntry {
                            key,
                            number,
                            name,
                            kind,
                            time,
                            duration,
                        }))
                        .await;
                    }
                    Message::TextShared { text, .. } if fresh && phone.can_share_text => {
                        self.tell(Update::TextShared(text)).await;
                    }
                    Message::PhoneColors { colors, .. } if fresh => {
                        self.tell(Update::Colors(colors)).await;
                    }
                    _ => {}
                }
                socket.send(phone.session.send(&Message::ack(id)?)?).await?;
                Ok(Phone::Secured(phone))
            }
        }
    }
}

#[cfg(test)]
mod probe_tests {
    use super::*;

    #[test]
    fn probe_matches_only_the_latest_ping_and_limits_frequency() {
        let mut probe = RelayProbe::default();
        let now = Instant::now();
        assert_eq!(probe.reply(0, now), None);
        let first = probe.start(now).unwrap();
        assert_eq!(probe.start(now + Duration::from_secs(1)), None);
        let next = now + Duration::from_secs(20);
        let second = probe.start(next).unwrap();
        let rtt = Duration::from_millis(120);
        assert_eq!(probe.reply(first, next), None);
        assert_eq!(probe.reply(second, next + rtt), Some(rtt));
        assert_eq!(probe.reply(second, next + rtt), None);
    }
}
