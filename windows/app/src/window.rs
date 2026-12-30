use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
    time::Duration,
};

use tether_core::{CallAction, CallKind, MediaAction};
use tether_native_engine::{
    self as engine, AppHandle, Event, View as State,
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
    glyphs,
    parts::{self, Kind},
    theme::{DARK, LIGHT, Palette},
};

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
    Refresh,
    Dismiss(Vec<(String, i64)>),
    Rule(String, Option<AppRule>),
    OpenReply(String),
    EditReply(String, String),
    SendReply(String),
    CloseReply(String),
    ForgetReply(String),
    Media(MediaAction),
    Call(CallAction),
    HideProblem,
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
    handle: Rc<Cell<usize>>,
    failure: String,
    dismissed: String,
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

    pub fn narrow(&self) -> bool {
        self.size.0 < 900.0
    }

    pub fn short(&self) -> bool {
        self.size.1 <= 640.0
    }

    pub fn side(&self) -> f64 {
        if self.narrow() { 16.0 } else { 24.0 }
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

    fn go(&mut self, section: Section) {
        let mut kept = self.session.kept.borrow_mut();
        if kept.section != Section::Settings {
            kept.before_settings = kept.section;
        }
        kept.section = section;
    }

    fn refresh(&mut self) {
        self.state = Rc::new(engine::view(self.app()));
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
        self.count();
    }

    fn count(&mut self) {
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
        let pairs = || received.iter().map(|(id, time)| (id.as_str(), *time));
        let looking = focused && *section == Section::Shared;
        self.badges.shared = seen_shared.unread(pairs(), pairs().filter(|_| looking));
    }

    fn banner(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let mut rows = Vec::new();
        let bar = |back: Color, content: View| -> View {
            Border::new()
                .background(back)
                .border_brush(p.line)
                .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
                .padding(Thickness::xy(12.0, 6.0))
                .content(content)
                .into()
        };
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
            let action = |kind, caption, action| -> View {
                parts::button(p, kind, caption, true)
                    .height(28.0)
                    .on_click(ctx.message(Message::Call(action)))
                    .into()
            };
            rows.push(keyed(
                "call",
                bar(
                    p.blue,
                    parts::across(12.0)
                        .horizontal_alignment(HorizontalAlignment::Center)
                        .children((
                            parts::middle(parts::strong(heading, p.on_blue)),
                            parts::middle(parts::text(
                                if caller.is_empty() {
                                    "Unknown caller"
                                } else {
                                    &caller
                                },
                                p.on_blue,
                            )),
                            parts::when(call.can_silence && !call.silenced, || {
                                action(Kind::Primary, "Silence", CallAction::Silence)
                            }),
                            parts::when(call.can_decline, || {
                                action(Kind::Danger, "Decline", CallAction::Decline)
                            }),
                        ))
                        .into(),
                ),
            ));
        }
        if let Some(problem) = self.problem() {
            rows.push(keyed(
                "problem",
                bar(
                    p.danger,
                    Grid::new()
                        .columns([GridLength::STAR, GridLength::Auto])
                        .column_spacing(12.0)
                        .children((
                            parts::text(problem, p.on_danger)
                                .is_text_selection_enabled(true)
                                .horizontal_alignment(HorizontalAlignment::Center)
                                .vertical_alignment(VerticalAlignment::Center)
                                .automation_id("problem")
                                .automation_live_setting(AutomationLiveSetting::Assertive),
                            parts::bare_button(p, Kind::Bare, true)
                                .width(28.0)
                                .height(28.0)
                                .padding(0.0)
                                .automation_name("Dismiss")
                                .grid_column(1)
                                .on_click(ctx.message(Message::HideProblem))
                                .content(parts::icon(glyphs::CLOSE, 14.0, p.on_danger)),
                        ))
                        .into(),
                ),
            ));
        }
        StackPanel::new().keyed_children(rows).into()
    }

    pub fn header(&self, glyph: &str, name: &str, more: Vec<View>) -> View {
        let p = &self.p;
        Border::new()
            .height(if self.short() { 48.0 } else { 56.0 })
            .border_brush(p.line)
            .border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0))
            .padding(Thickness::xy(self.side(), 0.0))
            .content(
                Grid::new()
                    .columns([GridLength::Auto, GridLength::Auto, GridLength::STAR])
                    .column_spacing(12.0)
                    .children((
                        parts::icon(glyph, 22.0, p.soft),
                        parts::title(name, p.ink)
                            .grid_column(1)
                            .vertical_alignment(VerticalAlignment::Center)
                            .automation_heading_level(AutomationHeadingLevel::Level1),
                        parts::across(12.0)
                            .grid_column(2)
                            .horizontal_alignment(HorizontalAlignment::Right)
                            .vertical_alignment(VerticalAlignment::Center)
                            .children(more),
                    )),
            )
            .into()
    }

    fn page(&self, ctx: &mut ViewContext<Self>) -> View {
        self.notifications(ctx)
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
            size: (960.0, 540.0),
            search: String::new(),
            app_filter: None,
            call_search: String::new(),
            call_filter: None,
            badges: Badges::default(),
            search_box: ElementRef::new(),
            handle: Rc::default(),
            failure: String::new(),
            dismissed: String::new(),
            placing: None,
            sent: Vec::new(),
        };
        window.refresh();
        let refreshed = engine::refresh_notifications(window.app());
        window.run(refreshed);
        window
    }

    fn update(&mut self, message: Message, context: &ComponentContext<Self>) {
        match message {
            Message::Signal(Signal::Engine(Event::State)) => self.refresh(),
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
            Message::Signal(Signal::Focused) => self.count(),
            Message::Signal(Signal::Engine(_)) => {}
            Message::Scheme(scheme) => {
                self.p = if scheme == ColorScheme::Dark {
                    DARK
                } else {
                    LIGHT
                };
            }
            Message::Size(size) => self.size = (size.width, size.height),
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
                self.go(section);
                self.count();
            }
            Message::ToggleSettings => {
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
            }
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
            Message::Media(action) => {
                if let Some(session) = self.state.media.as_ref().map(|media| media.session) {
                    let done = engine::media_control(self.app(), session, action);
                    self.run(done);
                }
            }
            Message::Call(action) => {
                if let Some(call) = self.state.incoming.incoming.as_ref().map(|call| call.call) {
                    let done = engine::call_control(self.app(), call, action);
                    self.run(done);
                }
            }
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
        let mut visuals = WindowVisuals::new()
            .client_size(960.0, 572.0)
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

        let content = Grid::new()
            .columns([GridLength::Auto, GridLength::STAR])
            .grid_row(2)
            .children((
                parts::when(self.state.set_up, || self.sidebar(ctx)),
                Border::new().grid_column(1).content(self.page(ctx)),
            ));
        let body = Grid::new()
            .background(self.p.bg)
            .rows([GridLength::Auto, GridLength::Auto, GridLength::STAR])
            .children((
                TitleBar::new().title(name.as_str()),
                Border::new().grid_row(1).content(self.banner(ctx)),
                content,
            ));
        Grid::new()
            .keyed_children([keyed(if self.p.dark { "dark" } else { "light" }, body)])
            .into()
    }
}

pub fn summary(state: &State) -> String {
    text::phone_summary(state)
}
