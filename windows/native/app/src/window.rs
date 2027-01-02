use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
    time::{Duration, Instant},
};

use tether_core::{CallAction, CallKind, MediaAction};
use tether_native_engine::{
    self as engine, AppHandle, Event, Qr, View as State,
    preferences::AppRule,
    ui::{
        clock,
        inbox::{self as lists, Seen},
        layout::{Bounds, Layout},
        replies::Replies,
        text,
    },
};
use windows_reactor::*;
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::{
    bridge::Signal,
    credits::{Crediting, Credits},
    desktop,
    find::{Finder, Finding},
    glyphs,
    parts::{self, Kind},
    photos::{Album, Browsing},
    player::{Player, Playing},
    screen::{Viewer, Viewing},
    settings::{Folds, Leaving, Setting, Updating},
    shared::Sharing,
    theme::{CLEAR, DARK, LIGHT, Palette},
};

const TITLE_BAR: f64 = 48.0;
const PAGE_HEADER: f64 = 68.0;
const BANNER: f64 = 60.0;
const ABOVE_CONTENT: f64 = 4.0;
const BELOW_CONTENT: f64 = 24.0;
const EDGE: f64 = 1.0;
const INLINE_PANE_FROM: f64 = 1008.0;
const KEY_0: u32 = 0x30;
const KEY_NUMPAD0: u32 = 0x60;
const KEY_ADD: u32 = 0x6b;
const KEY_SUBTRACT: u32 = 0x6d;
const KEY_F11: u32 = 0x7a;
const KEY_PLUS: u32 = 0xbb;
const KEY_MINUS: u32 = 0xbd;

const FIRST_SIZE: (f64, f64) = (1120.0, 630.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Home,
    Calls,
    Find,
    Screen,
    Shared,
    Photos,
    Settings,
}

pub struct Kept {
    pub opened_at: i64,
    pub section: Section,
    pub before_settings: Section,
    pub collapsed_apps: HashSet<String>,
    pub replies: Replies,
    pub seen_notifications: Seen,
    pub seen_calls: Seen,
    pub seen_shared: Seen,
}

pub struct Session {
    pub app: AppHandle,
    pub layout: RefCell<Layout>,
    pub kept: RefCell<Kept>,
    window: RefCell<Option<LocalSender<Message>>>,
}

impl Session {
    pub fn new(app: AppHandle) -> Self {
        Self {
            layout: RefCell::new(Layout::load(&app.identity().folders.config)),
            app,
            kept: RefCell::new(Kept {
                opened_at: clock::now(),
                section: Section::Home,
                before_settings: Section::Home,
                collapsed_apps: HashSet::new(),
                replies: Replies::default(),
                seen_notifications: Seen::default(),
                seen_calls: Seen::default(),
                seen_shared: Seen::default(),
            }),
            window: RefCell::new(None),
        }
    }

    pub fn tell(&self, signal: Signal) {
        let window = self.window.borrow().clone();
        if let Some(window) = window {
            let _ = window.send(Message::Signal(signal));
        }
    }

    fn save_layout(&self) {
        self.layout
            .borrow()
            .save(&self.app.identity().folders.config);
    }
}

#[derive(Clone)]
pub struct Input(pub Rc<Session>);

impl PartialEq for Input {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Badges {
    pub unread: usize,
    pub missed: usize,
    pub shared: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Signal(Signal),
    Scheme(ColorScheme),
    Size(WindowSize),
    Placement(WindowPlacement),
    SaveLayout,
    Handle(usize),
    Go(Section),
    ToggleSettings,
    ToggleSidebar,
    ToggleGroup,
    ToggleCompact,
    TogglePrivacy,
    ToggleApp(String),
    Search(String),
    AppFilter(Option<String>),
    ClearFilters,
    CallSearch(String),
    CallFilter(Option<CallKind>),
    ClearCallFilters,
    FocusSearch,
    SetupKey(String),
    SetUp,
    SetUpDone(Result<(), String>),
    Sharing(Sharing),
    Find(Finding),
    Photos(Browsing),
    Screen(Viewing),
    Setting(Setting),
    Credits(Crediting),
    Refresh,
    Dismiss(Vec<(String, i64)>),
    Rule(String, Option<AppRule>),
    OpenReply(String),
    EditReply(String, String),
    SendReply(String),
    CloseReply(String),
    ForgetReply(String),
    CopyCode(String, String),
    Media(MediaAction),
    PhoneVolume(f64),
    SoundVolume(f64),
    Player(Playing),
    Call(CallAction),
    HideProblem,
    PutOffUpdate,
}

pub struct Window {
    pub session: Rc<Session>,
    pub state: Rc<State>,
    pub p: Palette,
    pub size: (f64, f64),
    pub search: String,
    pub app_filter: Option<String>,
    pub call_search: String,
    pub call_filter: Option<CallKind>,
    pub badges: Badges,
    pub search_box: ElementRef<TextBox>,
    pub call_search_box: ElementRef<TextBox>,
    pub pane_open_over: bool,
    pub handle: Rc<Cell<usize>>,
    pub read_at: Instant,
    pub setup_key: String,
    pub connecting: bool,
    pub drawn_code: RefCell<Option<(Qr, EncodedImage)>>,
    pub share_text: String,
    pub copied_code: Option<(String, String)>,
    pub finder: Finder,
    pub album: Album,
    pub viewer: Viewer,
    pub player: Player,
    pub folds: Folds,
    pub leaving: Leaving,
    pub updating: Updating,
    pub ticking: Option<ComponentTimer>,
    pub credits: Option<Credits>,
    failure: String,
    dismissed: String,
    update_put_off: Option<String>,
    placing: Option<ComponentTimer>,
    sent: Vec<ComponentTimer>,
}

impl Window {
    pub fn app(&self) -> AppHandle {
        self.session.app.clone()
    }

    pub fn secured(&self) -> bool {
        self.state.link == "secured"
    }

    pub fn private(&self) -> bool {
        self.state.preferences.privacy
    }

    pub fn side(&self) -> f64 {
        24.0
    }

    fn wide(&self) -> bool {
        self.size.0 >= INLINE_PANE_FROM
    }

    pub fn pane_inline(&self) -> bool {
        self.wide() && !self.session.layout.borrow().collapsed
    }

    pub fn pane_over(&self) -> bool {
        self.pane_open_over && !self.wide()
    }

    pub fn section(&self) -> Section {
        self.session.kept.borrow().section
    }

    fn report(&mut self, problem: String) {
        self.failure = problem;
        self.dismissed.clear();
    }

    pub fn run<T>(&mut self, result: Result<T, String>) -> bool {
        let worked = result.is_ok();
        self.report(result.err().unwrap_or_default());
        worked
    }

    fn problem(&self) -> Option<&str> {
        let problem = if self.failure.is_empty() {
            self.state.problem.as_deref().unwrap_or_default()
        } else {
            &self.failure
        };
        (!problem.is_empty() && problem != self.dismissed).then_some(problem)
    }

    fn focused(&self) -> bool {
        self.handle.get() != 0 && unsafe { GetForegroundWindow() } as usize == self.handle.get()
    }

    pub fn go(&mut self, section: Section) {
        self.credits = None;
        let mut kept = self.session.kept.borrow_mut();
        if kept.section != Section::Settings {
            kept.before_settings = kept.section;
        }
        kept.section = section;
    }

    pub fn refresh(&mut self) {
        self.state = Rc::new(engine::view(self.app()));
        self.read_at = Instant::now();
        let pairing = self.state.qr.is_some();
        let mut kept = self.session.kept.borrow_mut();
        if !self.state.set_up {
            kept.section = Section::Home;
        } else if pairing {
            if kept.section != Section::Settings {
                kept.section = Section::Home;
            }
            kept.before_settings = Section::Home;
        }
        if !self.state.paired {
            kept.collapsed_apps.clear();
            self.search.clear();
            self.app_filter = None;
            self.call_search.clear();
            self.call_filter = None;
        }
        if self.state.preferences.privacy {
            self.search.clear();
            self.call_search.clear();
        }
        if let Some(app) = &self.app_filter
            && self.state.preferences.apps.get(app) == Some(&AppRule::Hide)
        {
            self.app_filter = None;
        }
        let visible = kept.section == Section::Home;
        let report = kept.replies.review(&self.state, visible);
        drop(kept);
        if let Some(report) = report {
            self.report(report);
        }
        if !self.state.set_up {
            self.leaving = Leaving::No;
        }
        self.review_screen();
        self.count();
    }

    fn arrive(&mut self, context: &ComponentContext<Self>) {
        self.look_at_photos();
        self.review_screen();
        if self.section() == Section::Find {
            self.lay_tiles(context);
        }
        self.tick(context);
        self.keep_time(context);
    }

    fn banners(&self) -> usize {
        let calling = self.secured() && self.state.incoming.incoming.is_some();
        usize::from(calling)
            + usize::from(self.shows_ringing())
            + usize::from(self.shows_update())
            + usize::from(self.problem().is_some())
    }

    fn shows_ringing(&self) -> bool {
        self.section() == Section::Find && self.state.find.ringing
    }

    fn shows_update(&self) -> bool {
        self.state.update.is_some() && self.state.update != self.update_put_off
    }

    fn content_width(&self) -> f64 {
        (self.size.0 - self.sidebar_width() - EDGE - 2.0 * self.side()).max(0.0)
    }

    pub fn stage(&self, bar: f64) -> (f64, f64) {
        let banners = BANNER * self.banners() as f64;
        if self.viewer.full.is_some() {
            return (self.size.0, (self.size.1 - banners - bar).max(0.0));
        }
        let above = TITLE_BAR + EDGE + banners + PAGE_HEADER + ABOVE_CONTENT;
        (
            (self.content_width() - 2.0 * EDGE).max(0.0),
            (self.size.1 - above - bar - BELOW_CONTENT - 2.0 * EDGE).max(0.0),
        )
    }

    pub fn clip(&self, content: View) -> View {
        ScrollViewer::new()
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .vertical_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .content(content)
            .into()
    }

    pub fn sheet_width(&self) -> f64 {
        self.content_width()
    }

    pub fn scroll(&self, content: View) -> View {
        ScrollViewer::new()
            .content(
                Border::new()
                    .width(self.sheet_width())
                    .margin(Thickness::new(
                        self.side(),
                        ABOVE_CONTENT,
                        self.side(),
                        BELOW_CONTENT,
                    ))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .content(content),
            )
            .into()
    }

    pub fn frame(&self) -> Border {
        parts::card(&self.p)
            .background(self.p.bg)
            .corner_radius(8.0)
            .margin(Thickness::new(
                self.side(),
                ABOVE_CONTENT,
                self.side(),
                BELOW_CONTENT,
            ))
    }

    pub fn sheet(&self, header: View, tools: impl Into<View>, list: View) -> View {
        Grid::new()
            .rows([GridLength::Auto, GridLength::Auto, GridLength::STAR])
            .children((
                header,
                Border::new().grid_row(1).content(tools),
                Border::new().grid_row(2).content(list),
            ))
            .into()
    }

    pub fn count(&mut self) {
        let focused = self.focused();
        let layout = self.session.layout.borrow();
        let mut kept = self.session.kept.borrow_mut();
        let Kept {
            opened_at,
            section,
            collapsed_apps,
            seen_notifications,
            seen_calls,
            seen_shared,
            ..
        } = &mut *kept;
        let opened_at = *opened_at;
        let state = &self.state;

        let shown = if focused && *section == Section::Home && state.paired {
            lists::matching(
                &state.notifications,
                &self.search,
                self.app_filter.as_deref(),
            )
        } else {
            Vec::new()
        };
        self.badges.unread = seen_notifications.unread(
            state
                .notifications
                .iter()
                .map(|item| (item.notification.key.as_str(), item.notification.time)),
            shown
                .iter()
                .filter(|item| !layout.group || !collapsed_apps.contains(&item.notification.app))
                .map(|item| (item.notification.key.as_str(), item.notification.time)),
        );

        let calls = if focused && *section == Section::Calls {
            lists::calls(&state.calls, &self.call_search, self.call_filter)
        } else {
            Vec::new()
        };
        let missed =
            |call: &&engine::CallView| call.kind == CallKind::Missed && call.time >= opened_at;
        self.badges.missed = seen_calls.unread(
            state
                .calls
                .iter()
                .filter(missed)
                .map(|call| (call.key.as_str(), call.time)),
            calls
                .into_iter()
                .filter(missed)
                .map(|call| (call.key.as_str(), call.time)),
        );

        let received: Vec<(String, i64)> = state
            .sharing
            .items
            .iter()
            .filter(|item| item.status == engine::sharing::TextStatus::Received)
            .map(|item| (item.id.to_string(), item.time as i64))
            .collect();
        let arrived = state
            .files
            .items
            .iter()
            .filter(|file| file.arrived())
            .map(|file| (format!("file-{}", file.id), file.time as i64));
        let received: Vec<_> = received.into_iter().chain(arrived).collect();
        let pairs = || received.iter().map(|(id, time)| (id.as_str(), *time));
        let looking = focused && *section == Section::Shared;
        self.badges.shared = seen_shared.unread(pairs(), pairs().filter(|_| looking));
    }

    fn banner(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let mut rows = Vec::new();
        let place = |bar: View| {
            Border::new()
                .margin(Thickness::new(self.side(), 12.0, self.side(), 0.0))
                .content(bar)
        };
        let told = |heading: &str, body: &str| {
            parts::across(8.0).children((
                parts::strong(heading, p.ink),
                parts::line(body, p.ink).max_width(self.content_width() * 0.5),
            ))
        };
        let information = || (glyphs::INFO, Brush::from(ThemeBrush::Accent));
        if let Some(call) = self
            .state
            .incoming
            .incoming
            .as_ref()
            .filter(|_| self.secured())
        {
            let caller = [&call.name, &call.number]
                .into_iter()
                .filter(|part| !part.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let heading = if call.silenced {
                "Ringer silenced"
            } else {
                "Incoming call"
            };
            let caller = if caller.is_empty() {
                "Unknown caller"
            } else {
                &caller
            };
            let action = |kind, caption, action| -> View {
                parts::button(kind, caption, true)
                    .on_click(ctx.message(Message::Call(action)))
                    .into()
            };
            let silence = call.can_silence && !call.silenced;
            rows.push(keyed(
                "call",
                place(parts::info_bar(
                    p,
                    p.notice,
                    (glyphs::CALL, ThemeBrush::Accent.into()),
                    told(heading, caller),
                    parts::shown([
                        silence.then(|| action(Kind::Accent, "Silence", CallAction::Silence)),
                        call.can_decline
                            .then(|| action(Kind::Standard, "Decline", CallAction::Decline)),
                    ]),
                )),
            ));
        }
        if self.shows_ringing() {
            rows.push(keyed(
                "ringing",
                place(parts::info_bar(
                    p,
                    p.notice,
                    information(),
                    told("Ringing", "It stops by itself after a minute."),
                    Vec::new(),
                )),
            ));
        }
        if let Some(version) = self.state.update.as_ref().filter(|_| self.shows_update()) {
            let installing = self.updating == Updating::Installing;
            let offer = format!(
                "{} {version} is ready to install.",
                self.session.app.identity().name
            );
            rows.push(keyed(
                "update",
                place(parts::info_bar(
                    p,
                    p.notice,
                    information(),
                    told("Update available", &offer),
                    vec![
                        parts::button(
                            Kind::Standard,
                            if installing { "Installing" } else { "Install" },
                            !installing,
                        )
                        .automation_id("update-install")
                        .on_click(ctx.message(Message::Setting(Setting::InstallUpdate)))
                        .into(),
                        parts::icon_button(glyphs::CLOSE, "Not now", !installing)
                            .on_click(ctx.message(Message::PutOffUpdate))
                            .tooltip("Not now. Settings keeps offering it"),
                    ],
                )),
            ));
        }
        if let Some(problem) = self.problem() {
            rows.push(keyed(
                "problem",
                place(parts::info_bar(
                    p,
                    p.danger,
                    (glyphs::WARNING, p.on_danger.into()),
                    parts::text(problem, p.ink)
                        .is_text_selection_enabled(true)
                        .automation_id("problem")
                        .automation_live_setting(AutomationLiveSetting::Assertive),
                    vec![
                        parts::icon_button(glyphs::CLOSE, "Dismiss", true)
                            .on_click(ctx.message(Message::HideProblem))
                            .into(),
                    ],
                )),
            ));
        }
        StackPanel::new().keyed_children(rows).into()
    }

    pub fn header(&self, name: &str, more: Vec<View>) -> View {
        self.header_after(None, name, more)
    }

    pub fn header_after(&self, before: Option<View>, name: &str, more: Vec<View>) -> View {
        let title = parts::title(name, self.p.ink)
            .grid_column(1)
            .vertical_alignment(VerticalAlignment::Center)
            .automation_heading_level(AutomationHeadingLevel::Level1);
        let before = before.map_or_else(parts::nothing, |before| {
            Border::new()
                .margin(Thickness::new(0.0, 0.0, 8.0, 0.0))
                .content(before)
                .into()
        });
        Border::new()
            .height(PAGE_HEADER)
            .padding(Thickness::new(self.side(), 20.0, self.side(), 12.0))
            .content(
                Grid::new()
                    .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
                    .children((
                        before,
                        title,
                        parts::across(8.0)
                            .grid_column(2)
                            .margin(Thickness::new(24.0, 0.0, 0.0, 0.0))
                            .vertical_alignment(VerticalAlignment::Center)
                            .children(more),
                    )),
            )
            .into()
    }

    fn title_bar(&self, ctx: &ViewContext<Self>) -> View {
        let name = &self.session.app.identity().name;
        let ready = self.state.set_up;
        let bar = TitleBar::new()
            .title(name.as_str())
            .preferred_height(WindowTitleBarHeight::Tall)
            .is_pane_toggle_button_visible(ready)
            .on_pane_toggle_requested(ctx.message(Message::ToggleSidebar))
            .content(parts::nothing());
        match Icon::image_uri("ms-appx:///icons/icon.png") {
            Ok(icon) => bar.icon(icon).into(),
            Err(_) => bar.into(),
        }
    }

    pub fn search(
        &self,
        ctx: &ViewContext<Self>,
        (value, hint, width): (&str, &str, f64),
        place: &ElementRef<TextBox>,
        on: fn(String) -> Message,
    ) -> View {
        let private = self.private();
        let field = TextBox::new()
            .text(value)
            .placeholder_text("Search")
            .is_enabled(!private)
            .padding(Thickness::new(11.0, 5.0, 36.0, 6.0))
            .automation_id("search")
            .automation_name(hint)
            .element_ref(place)
            .on_text_changed(ctx.callback(move |text: Rc<str>| on(text.to_string())));
        Grid::new()
            .width(width)
            .margin(Thickness::new(0.0, 0.0, 4.0, 0.0))
            .children((
                field,
                parts::icon(glyphs::SEARCH, 12.0, self.p.soft)
                    .horizontal_alignment(HorizontalAlignment::Right)
                    .margin(Thickness::new(0.0, 0.0, 12.0, 0.0)),
            ))
            .tooltip(if private {
                "Search is paused in privacy mode".into()
            } else {
                format!("{hint} (Ctrl+F)")
            })
    }

    fn keys(&self, ctx: &ViewContext<Self>) -> RoutedCallback<KeyEventInfo> {
        let forward = ctx.forward();
        let watching = self.watching();
        let full = self.viewer.full.is_some();
        let pane_over = self.pane_over();
        let player = self.shows_player();
        RoutedCallback::new(move |event: KeyEventInfo| {
            let control = event.modifiers.contains(InputModifiers::CONTROL);
            let act = match event.key.0 {
                key if player && key == VirtualKey::ESCAPE.0 => Message::Player(Playing::Close),
                key if control && !player && key == VirtualKey::F.0 => Message::FocusSearch,
                KEY_F11 if watching && !event.status.was_down => {
                    Message::Screen(Viewing::FullScreen(!full))
                }
                key if full && key == VirtualKey::ESCAPE.0 => {
                    Message::Screen(Viewing::FullScreen(false))
                }
                key if pane_over && key == VirtualKey::ESCAPE.0 => Message::ToggleSidebar,
                KEY_PLUS | KEY_ADD if watching && control => {
                    Message::Screen(Viewing::Zoom(1, None))
                }
                KEY_MINUS | KEY_SUBTRACT if watching && control => {
                    Message::Screen(Viewing::Zoom(-1, None))
                }
                KEY_0 | KEY_NUMPAD0 if watching && control => Message::Screen(Viewing::Fit),
                _ => return false,
            };
            forward.call(act);
            true
        })
    }

    fn page(&self, ctx: &mut ViewContext<Self>) -> View {
        if !self.state.set_up {
            return self.setup(ctx);
        }
        let section = self.section();
        if let Some(qr) = self
            .state
            .qr
            .as_ref()
            .filter(|_| section != Section::Settings)
        {
            return self.pairing(qr);
        }
        match section {
            Section::Home => self.notifications(ctx),
            Section::Calls => self.calls(ctx),
            Section::Find => self.finding(ctx),
            Section::Screen => self.screen(ctx),
            Section::Shared => self.links(ctx),
            Section::Photos => self.photos(ctx),
            Section::Settings => self.settings(ctx),
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.session.save_layout();
    }
}

impl Component for Window {
    type Input = Input;
    type Message = Message;

    fn create(input: &Input, context: &ComponentContext<Self>) -> Self {
        let session = input.0.clone();
        *session.window.borrow_mut() = Some(context.sender());
        let _ = context.run_window(|window| Message::Handle(window.as_raw() as usize));
        let mut window = Self {
            state: Rc::new(engine::view(session.app.clone())),
            session,
            p: LIGHT,
            size: FIRST_SIZE,
            search: String::new(),
            app_filter: None,
            call_search: String::new(),
            call_filter: None,
            badges: Badges::default(),
            search_box: ElementRef::new(),
            call_search_box: ElementRef::new(),
            pane_open_over: false,
            handle: Rc::default(),
            read_at: Instant::now(),
            setup_key: String::new(),
            connecting: false,
            drawn_code: RefCell::default(),
            share_text: String::new(),
            copied_code: None,
            finder: Finder::default(),
            album: Album::default(),
            viewer: Viewer::default(),
            player: Player::default(),
            folds: Folds::default(),
            leaving: Leaving::default(),
            updating: Updating::default(),
            ticking: None,
            credits: None,
            failure: String::new(),
            dismissed: String::new(),
            update_put_off: None,
            placing: None,
            sent: Vec::new(),
        };
        window.refresh();
        let refreshed = engine::refresh_notifications(window.app());
        window.run(refreshed);
        window.send_waiting_files();
        window
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::Signal(Signal::Engine(Event::State)) => {
                self.refresh();
                self.arrive(context);
            }
            Message::Signal(Signal::Engine(Event::Photos)) => self.look_at_photos(),
            Message::Signal(Signal::Engine(Event::ScreenFrame(frame))) => {
                self.receive_frame(frame);
            }
            Message::Signal(Signal::Video(picture)) => self.receive_video(picture),
            Message::Signal(Signal::Engine(Event::RelayLatency(latency))) => {
                Rc::make_mut(&mut self.state).relay_latency_ms = Some(latency);
            }
            Message::Signal(Signal::Engine(Event::ReplyResult(event))) => {
                let mut kept = self.session.kept.borrow_mut();
                let visible = kept.section == Section::Home;
                let report = kept.replies.finish(&self.state, &event, visible);
                drop(kept);
                if let Some(report) = report {
                    self.report(report);
                }
                self.sent.push(
                    context.set_timeout(Duration::from_secs(5), Message::ForgetReply(event.key)),
                );
            }
            Message::Signal(Signal::Files) => self.send_waiting_files(),
            Message::Signal(Signal::Focused) => self.count(),
            Message::Signal(Signal::Engine(_) | Signal::Clipboard) => {}
            Message::Scheme(scheme) => {
                self.p = if scheme == ColorScheme::Dark {
                    DARK
                } else {
                    LIGHT
                };
                self.arrive(context);
            }
            Message::Size(size) => {
                self.size = (size.width, size.height);
                self.pane_open_over = self.pane_over();
                if self.section() == Section::Find {
                    self.lay_tiles(context);
                }
            }
            Message::Placement(_) if self.viewer.full.is_some() => {}
            Message::Placement(place) => {
                self.session.layout.borrow_mut().bounds = Some(Bounds {
                    x: place.x,
                    y: place.y,
                    width: place.width,
                    height: place.height,
                    maximized: place.maximized,
                });
                self.placing =
                    Some(context.set_timeout(Duration::from_secs(1), Message::SaveLayout));
            }
            Message::SaveLayout => {
                self.placing = None;
                self.session.save_layout();
            }
            Message::Handle(handle) => {
                self.handle.set(handle);
                self.count();
            }
            Message::Go(section) => {
                self.pane_open_over = false;
                self.go(section);
                self.count();
                let find = &self.state.find;
                if section == Section::Find && self.secured() && find.can_locate && !find.locating {
                    self.find(Finding::Locate, context);
                }
                if section == Section::Photos {
                    self.browse(Browsing::Refresh);
                }
                self.arrive(context);
            }
            Message::ToggleSettings => {
                self.pane_open_over = false;
                let next = {
                    let kept = self.session.kept.borrow();
                    if kept.section == Section::Settings {
                        kept.before_settings
                    } else {
                        Section::Settings
                    }
                };
                self.go(next);
                self.count();
                self.arrive(context);
            }
            Message::ToggleSidebar if !self.wide() => self.pane_open_over = !self.pane_open_over,
            Message::ToggleSidebar | Message::ToggleGroup | Message::ToggleCompact => {
                {
                    let mut layout = self.session.layout.borrow_mut();
                    match message {
                        Message::ToggleSidebar => layout.collapsed = !layout.collapsed,
                        Message::ToggleGroup => layout.group = !layout.group,
                        _ => layout.compact = !layout.compact,
                    }
                }
                self.session.save_layout();
                self.count();
            }
            Message::TogglePrivacy => {
                let done = engine::set_privacy(self.app(), !self.private());
                self.run(done);
            }
            Message::ToggleApp(app) => {
                {
                    let apps = &mut self.session.kept.borrow_mut().collapsed_apps;
                    if !apps.remove(&app) {
                        apps.insert(app);
                    }
                }
                self.count();
            }
            Message::Search(text) => {
                self.search = text;
                self.count();
            }
            Message::AppFilter(app) => {
                self.app_filter = app;
                self.count();
            }
            Message::ClearFilters => {
                self.search.clear();
                self.app_filter = None;
                let _ = self.search_box.request_focus();
                self.count();
            }
            Message::CallSearch(text) => {
                self.call_search = text;
                self.count();
            }
            Message::CallFilter(kind) => {
                self.call_filter = kind;
                self.count();
            }
            Message::ClearCallFilters => {
                self.call_search.clear();
                self.call_filter = None;
                let _ = self.call_search_box.request_focus();
                self.count();
            }
            Message::FocusSearch => {
                if self.state.paired {
                    let _ = match self.section() {
                        Section::Home => self.search_box.request_focus(),
                        Section::Calls => self.call_search_box.request_focus(),
                        _ => return,
                    };
                }
            }
            Message::SetupKey(key) => self.setup_key = key,
            Message::SetUp => self.connect(context),
            Message::SetUpDone(result) => {
                self.connecting = false;
                if self.run(result) {
                    self.setup_key.clear();
                }
            }
            Message::Sharing(act) => self.share(act, context),
            Message::Find(act) => self.find(act, context),
            Message::Photos(act) => self.browse(act),
            Message::Screen(act) => self.view_screen(act, context),
            Message::Setting(setting) => self.set(setting, context),
            Message::Credits(act) => self.credit(act, context),
            Message::Refresh => {
                let done = engine::refresh_notifications(self.app());
                self.run(done);
            }
            Message::Dismiss(items) => {
                let items = items
                    .into_iter()
                    .map(|(key, time)| tether_core::NotificationRef { key, time })
                    .collect();
                let done = engine::clear_notifications(self.app(), items);
                self.run(done);
            }
            Message::Rule(app, rule) => {
                let done = engine::set_app_rule(self.app(), app, rule);
                self.run(done);
            }
            Message::OpenReply(key) => {
                if let Some(item) = self
                    .state
                    .notifications
                    .iter()
                    .find(|item| item.notification.key == key)
                {
                    self.session.kept.borrow_mut().replies.open(item);
                }
            }
            Message::EditReply(key, text) => {
                self.session.kept.borrow_mut().replies.edit(&key, text);
            }
            Message::SendReply(key) => {
                let ready = self
                    .session
                    .kept
                    .borrow_mut()
                    .replies
                    .send(&self.state, &key);
                if let Some((time, text)) = ready
                    && let Err(problem) =
                        engine::reply_to_notification(self.app(), key.clone(), time, text)
                {
                    self.session
                        .kept
                        .borrow_mut()
                        .replies
                        .refused(&key, problem);
                }
            }
            Message::CloseReply(key) => self.session.kept.borrow_mut().replies.close(&key),
            Message::ForgetReply(key) => {
                self.session.kept.borrow_mut().replies.forget_sent(&key);
            }
            Message::CopyCode(key, code) => {
                let copied = engine::clipboard::copy(&code);
                self.copied_code = self.run(copied).then_some((key, code));
            }
            Message::Media(action) => {
                if let Some(session) = self.state.media.as_ref().map(|media| media.session) {
                    let done = engine::media_control(self.app(), session, action);
                    self.run(done);
                }
            }
            Message::PhoneVolume(level) => {
                let level = level.round() as u32;
                if self
                    .state
                    .volume
                    .is_some_and(|volume| volume.level != level)
                {
                    let done = engine::set_phone_volume(self.app(), level);
                    self.run(done);
                }
            }
            Message::SoundVolume(percent) => {
                let percent = percent.round() as u8;
                if self.state.screen.sound_volume != percent {
                    let done = engine::set_sound_volume(self.app(), percent);
                    self.run(done);
                }
            }
            Message::Player(act) => self.play(act, context),
            Message::Call(action) => {
                if let Some(call) = self.state.incoming.incoming.as_ref().map(|call| call.call) {
                    let done = engine::call_control(self.app(), call, action);
                    self.run(done);
                }
            }
            Message::PutOffUpdate => self.update_put_off = self.state.update.clone(),
            Message::HideProblem => {
                self.dismissed = self.problem().unwrap_or_default().to_owned();
                self.failure.clear();
            }
        }
    }

    fn view(&self, _: &Input, ctx: &mut ViewContext<Self>) -> View {
        ctx.on_color_scheme(ctx.callback(Message::Scheme));
        ctx.on_window_size(ctx.callback(Message::Size));
        ctx.on_window_placement(ctx.callback(Message::Placement));
        let name = &self.session.app.identity().name;
        let (width, height) = desktop::fitting(FIRST_SIZE);
        let mut visuals = WindowVisuals::new()
            .backdrop(SystemBackdrop::Mica)
            .client_size(width, height)
            .constraints(WindowConstraints {
                min_width: Some(760.0),
                min_height: Some(512.0),
                ..WindowConstraints::default()
            })
            .icon(
                std::env::current_exe()
                    .unwrap_or_default()
                    .with_file_name("icons")
                    .join("icon.ico")
                    .display()
                    .to_string(),
            );
        if let Some(bounds) = self.session.layout.borrow().bounds {
            visuals = visuals.initial_placement(WindowPlacement {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
                maximized: bounds.maximized,
            });
        }
        ctx.window_visuals(visuals);
        ctx.window_title(name.as_str());
        let typing = self.typing();
        let stage = self.stage_border();
        ctx.use_effect("typing", typing, move || {
            if typing {
                let _ = stage.request_focus();
            }
            None
        });

        let full = self.viewer.full.is_some();
        let player = self.shows_player() && !full;
        let p = &self.p;
        let page = Grid::new()
            .rows([GridLength::Auto, GridLength::STAR])
            .children((
                self.banner(ctx),
                Border::new().grid_row(1).content(self.page(ctx)),
            ));
        let layer = if self.state.set_up && !full {
            Border::new()
                .background(p.layer)
                .border_brush(p.stroke)
                .border_thickness(Thickness::new(EDGE, EDGE, 0.0, 0.0))
                .corner_radius(CornerRadius::new(8.0, 0.0, 0.0, 0.0))
        } else {
            Border::new()
        };
        let content = Grid::new()
            .columns([GridLength::Auto, GridLength::STAR])
            .grid_row(1)
            .children((
                parts::when(self.state.set_up && !full, || self.sidebar(ctx)),
                layer.grid_column(1).content(page),
                Border::new()
                    .grid_column_span(2)
                    .is_hit_test_visible(self.pane_over())
                    .content(parts::when(self.pane_over() && !full, || {
                        self.sidebar_over(ctx)
                    })),
            ));
        let body = Grid::new()
            .background(if full { p.bg } else { CLEAR })
            .rows([GridLength::Auto, GridLength::STAR])
            .children((
                parts::when(!full, || self.title_bar(ctx)),
                content,
                Border::new()
                    .grid_row_span(2)
                    .is_hit_test_visible(player)
                    .content(parts::when(player, || self.big_player(ctx))),
            ));
        self.takes_files(ctx, Border::new())
            .on_preview_key_down(self.keys(ctx))
            .content(
                Grid::new()
                    .keyed_children([keyed(if self.p.dark { "dark" } else { "light" }, body)]),
            )
            .content_dialog(self.leaving_dialog(ctx))
    }
}

pub fn summary(state: &State) -> String {
    text::phone_summary(state)
}
