use std::time::Duration;

use tether_native_engine::{
    self as engine,
    alerts::AlertSettings,
    preferences::AppRule,
    ui::{clock, text},
};
use windows_reactor::*;

use crate::{
    credits::Crediting,
    glyphs,
    parts::{self, Kind},
    window::{Message, Section, Window},
};

const DELAYS: [(u8, &str); 6] = [
    (0, "Off"),
    (1, "1 minute"),
    (2, "2 minutes"),
    (5, "5 minutes"),
    (10, "10 minutes"),
    (30, "30 minutes"),
];

const WIDEST: f64 = 1000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fold {
    Relay,
    Battery,
    Apps,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Folds {
    relay: bool,
    battery: bool,
    apps: bool,
}

impl Default for Folds {
    fn default() -> Self {
        Self {
            relay: true,
            battery: true,
            apps: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Fold(Fold, bool),
    Mute(bool),
    Alerts(AlertSettings),
    Dnd(bool),
    Clipboard(bool),
    Autostart(bool),
    AskUnpair,
    Answer(bool),
    UnpairDone(Result<(), String>),
    AskDirect,
    AnswerDirect(bool),
    Direct(bool),
    DirectDone(Result<(), String>),
    CheckForUpdates,
    Checked(Result<Option<String>, String>),
    InstallUpdate,
    NotInstalled(String),
    Tick,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Leaving {
    #[default]
    No,
    Asking,
    Working,
    RelayFailed(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Switching {
    #[default]
    No,
    Asking,
    Working,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Updating {
    #[default]
    Idle,
    Checking,
    Latest,
    Installing,
}

impl Window {
    pub fn set(&mut self, setting: Setting, context: &ComponentContext<Self>) {
        match setting {
            Setting::Fold(fold, open) => {
                let folds = &mut self.folds;
                match fold {
                    Fold::Relay => folds.relay = open,
                    Fold::Battery => folds.battery = open,
                    Fold::Apps => folds.apps = open,
                }
            }
            Setting::Mute(muted) => {
                let done = engine::set_muted(self.app(), muted);
                self.run(done);
            }
            Setting::Alerts(alerts) => {
                let done = engine::set_phone_alerts(self.app(), alerts);
                self.run(done);
            }
            Setting::Dnd(on) => {
                let done = engine::set_dnd(self.app(), on);
                self.run(done);
            }
            Setting::Clipboard(enabled) => {
                let done = engine::set_clipboard(self.app(), enabled);
                self.run(done);
            }
            Setting::Autostart(enabled) => {
                let done = engine::set_autostart(self.app(), enabled);
                self.run(done);
                self.refresh();
            }
            Setting::AskUnpair => self.leaving = Leaving::Asking,
            Setting::Answer(sure) => {
                let without_relay = matches!(self.leaving, Leaving::RelayFailed(_));
                self.leaving = if sure { Leaving::Working } else { Leaving::No };
                if sure {
                    let done = context.completion();
                    let work = engine::unpair(self.app(), without_relay);
                    engine::spawn(async move {
                        let result = engine::settled(work).await;
                        let _ = done.complete(Message::Setting(Setting::UnpairDone(result)));
                    });
                }
            }
            Setting::UnpairDone(result) => {
                self.leaving = result.err().map_or(Leaving::No, Leaving::RelayFailed);
            }
            Setting::AskDirect => self.switching = Switching::Asking,
            Setting::AnswerDirect(true) => self.switch_direct(true, context),
            Setting::AnswerDirect(false) => self.switching = Switching::No,
            Setting::Direct(on) => self.switch_direct(on, context),
            Setting::DirectDone(result) => {
                self.switching = Switching::No;
                self.refresh();
                if self.run(result) && !self.state.paired {
                    self.go(Section::Home);
                }
            }
            Setting::CheckForUpdates => {
                self.updating = Updating::Checking;
                let done = context.completion();
                let work = engine::check_for_updates(self.app());
                engine::spawn(async move {
                    let result = engine::settled(work).await;
                    let _ = done.complete(Message::Setting(Setting::Checked(result)));
                });
            }
            Setting::Checked(result) => {
                self.updating = match &result {
                    Ok(None) => Updating::Latest,
                    _ => Updating::Idle,
                };
                self.run(result);
            }
            Setting::InstallUpdate => {
                self.updating = Updating::Installing;
                let done = context.completion();
                let work = engine::install_update(self.app());
                engine::spawn(async move {
                    if let Err(problem) = engine::settled(work).await {
                        let _ = done.complete(Message::Setting(Setting::NotInstalled(problem)));
                    }
                });
            }
            Setting::NotInstalled(problem) => {
                self.updating = Updating::Idle;
                self.run::<()>(Err(problem));
            }
            Setting::Tick => self.ticking = None,
        }
        self.tick(context);
    }

    fn switch_direct(&mut self, on: bool, context: &ComponentContext<Self>) {
        if self.switching == Switching::Working {
            return;
        }
        self.switching = Switching::Working;
        self.run::<()>(Ok(()));
        let done = context.completion();
        let work = engine::set_direct(self.app(), on);
        engine::spawn(async move {
            let result = engine::settled(work).await;
            let _ = done.complete(Message::Setting(Setting::DirectDone(result)));
        });
    }

    fn about(&self) -> String {
        let identity = self.session.app.identity();
        format!("{} {} (native)", identity.name, env!("TETHER_VERSION"))
    }

    pub fn tick(&mut self, context: &ComponentContext<Self>) {
        let wanted =
            self.section() == Section::Settings && self.credits.is_none() && self.secured();
        if !wanted {
            self.ticking = None;
        } else if self.ticking.is_none() {
            self.ticking =
                Some(context.set_timeout(Duration::from_secs(1), Message::Setting(Setting::Tick)));
        }
    }

    pub fn dialog(&self, ctx: &ViewContext<Self>) -> ContentDialog {
        if self.switching == Switching::Asking {
            self.direct_dialog(ctx)
        } else {
            self.leaving_dialog(ctx)
        }
    }

    fn direct_dialog(&self, ctx: &ViewContext<Self>) -> ContentDialog {
        let kept = if self.state.relay.is_some() {
            "Your relay pairing is kept, and comes back when you turn this off."
        } else {
            "You can still set up a relay later."
        };
        let words = [
            "This is still being tested and may not work with your router.",
            "Your phone connects straight to this PC instead of through a relay. Everything stays end-to-end encrypted.",
            "Tether opens a port on this PC and asks your router to open it to the internet. Windows asks for an administrator's approval.",
            "Your phone has to scan a new code, with the newest Tether.",
            kept,
        ];
        ContentDialog::new()
            .title("Connect without a relay?")
            .content(
                parts::down(8.0).children(
                    words
                        .map(|line| {
                            View::from(
                                parts::text(line, self.p.soft).text_wrapping(TextWrapping::Wrap),
                            )
                        })
                        .to_vec(),
                ),
            )
            .primary_button_text("Turn on")
            .close_button_text("Cancel")
            .default_button(ContentDialogButton::Close)
            .is_open(true)
            .on_closed(ctx.callback(|result| {
                Message::Setting(Setting::AnswerDirect(
                    result == ContentDialogResult::Primary,
                ))
            }))
    }

    fn leaving_dialog(&self, ctx: &ViewContext<Self>) -> ContentDialog {
        let failed = match &self.leaving {
            Leaving::RelayFailed(problem) => Some(problem),
            _ => None,
        };
        let (title, body, action) = match failed {
            Some(problem) => (
                "The relay could not be told",
                format!("{problem}. You can still forget the pairing on this PC."),
                "Forget anyway",
            ),
            None if self.state.direct.is_some() => (
                "Unpair this PC?",
                "Notifications stop arriving. Tether then shows a new code for your phone to scan.".to_owned(),
                "Unpair",
            ),
            None => (
                "Unpair this PC?",
                "Notifications stop arriving. To pair again, you need a new setup key from your relay.".to_owned(),
                "Unpair",
            ),
        };
        ContentDialog::new()
            .title(title)
            .content(parts::text(body, self.p.soft))
            .primary_button_text(action)
            .close_button_text("Cancel")
            .default_button(ContentDialogButton::Close)
            .is_open(matches!(
                self.leaving,
                Leaving::Asking | Leaving::RelayFailed(_)
            ))
            .on_closed(ctx.callback(|result| {
                Message::Setting(Setting::Answer(result == ContentDialogResult::Primary))
            }))
    }

    fn line(&self, glyph: &str, name: &str, note: &str, control: View) -> Grid {
        self.line_of(
            glyph,
            vec![parts::text(name, self.p.ink).into(), self.note(note).into()],
            control,
        )
    }

    fn line_of(&self, glyph: &str, words: Vec<View>, control: View) -> Grid {
        Grid::new()
            .min_height(68.0)
            .columns([GridLength::Pixel(20.0), GridLength::STAR, GridLength::Auto])
            .column_spacing(16.0)
            .children((
                parts::icon(glyph, 20.0, self.p.ink),
                parts::down(0.0)
                    .grid_column(1)
                    .margin(Thickness::xy(0.0, 12.0))
                    .vertical_alignment(VerticalAlignment::Center)
                    .children(words),
                Border::new()
                    .grid_column(2)
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(control),
            ))
    }

    fn note(&self, value: &str) -> TextBlock {
        parts::caption(value, self.p.soft).text_wrapping(TextWrapping::Wrap)
    }

    fn row(&self, line: Grid) -> View {
        parts::card(&self.p)
            .padding(Thickness::xy(16.0, 0.0))
            .content(line)
            .into()
    }

    fn fold(
        &self,
        ctx: &ViewContext<Self>,
        fold: Fold,
        name: &str,
        open: bool,
        header: Grid,
        rows: Vec<View>,
    ) -> View {
        let p = &self.p;
        let rows: Vec<View> = rows
            .into_iter()
            .map(|row| {
                Border::new()
                    .border_brush(p.divider)
                    .border_thickness(Thickness::new(0.0, 1.0, 0.0, 0.0))
                    .padding(Thickness::new(52.0, 0.0, 16.0, 0.0))
                    .content(row)
                    .into()
            })
            .collect();
        Expander::new()
            .is_expanded(open)
            .horizontal_alignment(HorizontalAlignment::Stretch)
            .horizontal_content_alignment(HorizontalAlignment::Stretch)
            .automation_name(name)
            .on_is_expanded_changed(
                ctx.callback(move |open| Message::Setting(Setting::Fold(fold, open))),
            )
            .header(header)
            .content(parts::down(0.0).margin(-16.0).children(rows))
            .into()
    }

    fn inside(&self, words: impl Into<View>, control: impl Into<View>) -> View {
        Grid::new()
            .min_height(44.0)
            .columns([GridLength::STAR, GridLength::Auto])
            .column_spacing(16.0)
            .children((
                Border::new()
                    .margin(Thickness::xy(0.0, 8.0))
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(words),
                Border::new()
                    .grid_column(1)
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(control),
            ))
            .into()
    }

    fn switch(
        &self,
        ctx: &ViewContext<Self>,
        name: &str,
        id: &str,
        on: bool,
        enabled: bool,
        message: fn(bool) -> Setting,
    ) -> View {
        parts::across(12.0)
            .children((
                parts::words(if on { "On" } else { "Off" }),
                ToggleSwitch::new()
                    .is_on(on)
                    .is_enabled(enabled)
                    .min_width(0.0)
                    .width(40.0)
                    .on_content(parts::nothing())
                    .off_content(parts::nothing())
                    .automation_id(id)
                    .automation_name(name)
                    .on_toggled(ctx.callback(move |on| Message::Setting(message(on)))),
            ))
            .into()
    }

    pub fn group(&self, name: &str, rows: Vec<View>) -> View {
        parts::down(4.0)
            .children((
                parts::section(name, &self.p).margin(Thickness::new(0.0, 0.0, 0.0, 4.0)),
                parts::down(4.0).children(rows),
            ))
            .into()
    }

    fn phone_row(&self, ctx: &ViewContext<Self>) -> View {
        let state = &self.state;
        let working = self.leaving == Leaving::Working;
        let can_unpair = state.paired || state.direct.is_none();
        let (name, note) = if state.paired {
            (
                state
                    .phone_status
                    .as_ref()
                    .map_or("Your phone", |phone| phone.name.as_str()),
                "Paired with this PC. Unpair to stop receiving its notifications.",
            )
        } else if state.direct.is_some() {
            (
                "No phone paired yet",
                "Scan the code on the Notifications page with your phone.",
            )
        } else {
            (
                "No phone paired yet",
                "Unpair to start again with a new setup key.",
            )
        };
        let unpair = parts::button(
            Kind::Standard,
            if working { "Unpairing" } else { "Unpair" },
            can_unpair && !working,
        )
        .automation_id("unpair")
        .on_click(ctx.message(Message::Setting(Setting::AskUnpair)));
        self.row(self.line(glyphs::PHONE, name, note, unpair.into()))
    }

    fn relay_rows(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let state = &self.state;
        let relay = state.relay.as_deref().unwrap_or_default();
        let uptime = state.uptime_ms.filter(|_| self.secured()).map(|shown| {
            let length = text::duration((shown + self.read_at.elapsed().as_millis() as u64) / 1000);
            if length.is_empty() {
                "0:00".to_owned()
            } else {
                length
            }
        });
        let last = state.last_sync.map_or_else(
            || "None yet".to_owned(),
            |time| clock::when(time as i64, clock::now()),
        );
        let reading = |name: &str, value: String| {
            self.inside(parts::text(name, p.ink), parts::text(value, p.soft))
        };
        let (access, warn) = text::access(state);
        let missing = text::unavailable(state);
        let check = parts::icon_button(
            glyphs::REFRESH,
            "Check notification access",
            text::can_refresh(state),
        )
        .on_click(ctx.message(Message::Refresh))
        .tooltip("Refresh notifications to check access");
        let access = parts::down(0.0).children(parts::shown([
            Some(parts::text("Notification access", p.ink).into()),
            Some(
                parts::caption(access, if warn { p.warning } else { p.soft })
                    .text_wrapping(TextWrapping::Wrap)
                    .automation_live_setting(AutomationLiveSetting::Polite)
                    .into(),
            ),
            (!missing.is_empty()).then(|| self.note(&missing).into()),
        ]));
        let insecure = relay.to_lowercase().starts_with("ws://").then(|| {
            let warning = parts::text("This relay uses ws://, which sends your channel token unencrypted. Use wss:// outside a trusted LAN. Notifications and calls stay encrypted by Noise.", p.warning);
            self.inside(warning, parts::nothing())
        });
        let moved = state
            .direct
            .as_ref()
            .filter(|direct| direct.moved)
            .map(|_| self.inside(parts::text(text::MOVED, p.warning), parts::nothing()));
        let (name, heading, place) = match &state.direct {
            Some(direct) => (
                "Direct connection",
                "Connecting without a relay",
                text::addresses(direct),
            ),
            None => ("Relay", text::relay(state.link), relay.to_owned()),
        };
        let header = self.line_of(
            if state.direct.is_some() {
                glyphs::WIFI
            } else {
                glyphs::HUB
            },
            vec![
                parts::text(heading, p.ink).into(),
                self.note(&place).is_text_selection_enabled(true).into(),
            ],
            parts::caption(text::detail(state), p.soft).into(),
        );
        let change = state.direct.is_none().then(|| {
            self.inside(
                self.note("To use a different relay, unpair and paste a setup key from it."),
                parts::nothing(),
            )
        });
        self.fold(
            ctx,
            Fold::Relay,
            name,
            self.folds.relay,
            header,
            parts::shown([
                insecure,
                moved,
                Some(reading(
                    if state.direct.is_some() {
                        "Latency"
                    } else {
                        "Relay latency"
                    },
                    text::latency(state.relay_latency_ms),
                )),
                Some(reading("Link uptime", uptime.unwrap_or_else(|| "—".into()))),
                Some(reading("Last sync", last)),
                Some(self.inside(access, check)),
                change,
            ]),
        )
    }

    fn battery_rows(&self, ctx: &ViewContext<Self>) -> View {
        let alerts = self.state.preferences.alerts;
        let tick = |level: &str, when: &str, on: bool, change: fn(&mut AlertSettings, bool)| {
            let choice = CheckBox::new()
                .is_checked(Some(on))
                .min_width(0.0)
                .automation_name(format!("Battery alert at {level}"))
                .on_is_checked_changed(ctx.callback(move |checked: Option<bool>| {
                    let mut next = alerts;
                    change(&mut next, checked == Some(true));
                    Message::Setting(Setting::Alerts(next))
                }))
                .content(format!("At {level} when {when}").as_str());
            self.inside(choice, parts::nothing())
        };
        let chosen: Vec<&str> = [
            (alerts.low, "15%"),
            (alerts.charged, "80%"),
            (alerts.full, "100%"),
        ]
        .into_iter()
        .filter_map(|(on, level)| on.then_some(level))
        .collect();
        let chosen = if chosen.is_empty() {
            "Off".to_owned()
        } else {
            chosen.join(", ")
        };
        self.fold(
            ctx,
            Fold::Battery,
            "Battery alerts",
            self.folds.battery,
            self.line(
                glyphs::BATTERY,
                "Battery alerts",
                "Get a pop-up when the phone is low or has charged.",
                parts::caption(chosen, self.p.soft).into(),
            ),
            vec![
                tick("15%", "low", alerts.low, |alerts, on| alerts.low = on),
                tick("80%", "charging", alerts.charged, |alerts, on| {
                    alerts.charged = on;
                }),
                tick("100%", "charging", alerts.full, |alerts, on| {
                    alerts.full = on;
                }),
            ],
        )
    }

    fn alert_rows(&self, ctx: &ViewContext<Self>) -> Vec<View> {
        let p = &self.p;
        let state = &self.state;
        let alerts = state.preferences.alerts;
        let delay = DELAYS
            .iter()
            .position(|(minutes, _)| *minutes == alerts.disconnect_minutes)
            .unwrap_or(0);
        let mute = self.switch(
            ctx,
            "Mute pop-ups",
            "mute-popups",
            state.preferences.muted,
            true,
            Setting::Mute,
        );
        let mut notes = vec![
            parts::text("Mute pop-ups", p.ink).into(),
            self.note("Notifications still appear in the list, without Windows pop-ups.")
                .into(),
        ];
        if state.paused {
            notes.push(
                self.note("Pop-ups are temporarily muted from the tray.")
                    .into(),
            );
        }
        if state.preferences.muted || state.paused {
            notes.push(
                self.note("Phone alerts are paused while pop-ups are muted.")
                    .into(),
            );
        }
        let wait = ComboBox::new()
            .min_width(130.0)
            .automation_id("disconnect-delay")
            .automation_name("Phone disconnected")
            .items_source(DELAYS.map(|(_, name)| name.to_owned()).to_vec())
            .selected_index(delay)
            .on_selection_changed(ctx.callback(move |index: Option<usize>| {
                let (minutes, _) = DELAYS[index.unwrap_or(0).min(DELAYS.len() - 1)];
                Message::Setting(Setting::Alerts(AlertSettings {
                    disconnect_minutes: minutes,
                    ..alerts
                }))
            }));
        vec![
            self.row(self.line_of(glyphs::BELL_OFF, notes, mute)),
            self.battery_rows(ctx),
            self.row(self.line(
                glyphs::UNLINKED,
                "Phone disconnected",
                "Get a pop-up if the phone stays disconnected for this long.",
                wait.into(),
            )),
            self.app_rows(ctx),
        ]
    }

    fn app_rows(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let apps = &self.state.preferences.apps;
        let count = match apps.len() {
            0 => "None".to_owned(),
            1 => "1 app".to_owned(),
            count => format!("{count} apps"),
        };
        let mut rows: Vec<View> = apps
            .iter()
            .map(|(app, rule)| {
                let note = match rule {
                    AppRule::Mute => "Pop-ups muted",
                    AppRule::Hide => "Hidden",
                };
                self.inside(
                    parts::down(0.0).children((parts::text(app, p.ink), self.note(note))),
                    parts::button(Kind::Standard, "Restore", true)
                        .automation_name(format!("Restore {app}"))
                        .on_click(ctx.message(Message::Rule(app.clone(), None))),
                )
            })
            .collect();
        rows.push(self.inside(
            self.note("Apps with the same name share a setting."),
            parts::nothing(),
        ));
        self.fold(
            ctx,
            Fold::Apps,
            "Muted and hidden apps",
            self.folds.apps,
            self.line(
                glyphs::APPS,
                "Muted and hidden apps",
                "Right-click a notification to mute or hide its app on this PC.",
                parts::caption(count, p.soft).into(),
            ),
            rows,
        )
    }

    fn general_rows(&self, ctx: &ViewContext<Self>) -> Vec<View> {
        let p = &self.p;
        let state = &self.state;
        let dnd = &state.dnd;
        let quiet = self.switch(
            ctx,
            "Do not disturb",
            "dnd-toggle",
            dnd.on,
            self.secured() && dnd.available && (!dnd.on || dnd.can_turn_off),
            Setting::Dnd,
        );
        let clipboard = self.switch(
            ctx,
            "Sync clipboard",
            "clipboard",
            state.preferences.clipboard,
            true,
            Setting::Clipboard,
        );
        let startup = self.switch(
            ctx,
            "Start with Windows",
            "autostart",
            state.autostart,
            true,
            Setting::Autostart,
        );
        vec![
            self.row(self.line_of(
                glyphs::DND,
                vec![
                        parts::text("Do not disturb", p.ink).into(),
                        self.note(text::dnd(state))
                            .automation_live_setting(AutomationLiveSetting::Polite)
                            .into(),
                    ],
                quiet,
            )),
            self.row(self.line_of(
                glyphs::COPY,
                vec![
                        parts::text("Sync clipboard", p.ink).into(),
                        self.note(text::clipboard(state))
                            .automation_id("clipboard-status")
                            .automation_live_setting(AutomationLiveSetting::Polite)
                            .into(),
                    ],
                clipboard,
            )),
            self.row(self.line(
                glyphs::POWER,
                "Start with Windows",
                "Starts minimized in the tray when you sign in.",
                startup,
            )),
        ]
    }

    fn direct_row(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let working = self.switching == Switching::Working;
        let mut words = vec![
            parts::text("Connect without a relay", p.ink).into(),
            self.note("Still in testing. Your phone connects straight to this PC, and your router is asked to let it in from outside.")
                .into(),
        ];
        if let Some(direct) = &self.state.direct {
            let (heading, reason, warn) = text::reach(direct);
            words.push(
                parts::caption(
                    format!("{heading}. {reason}"),
                    if warn { p.warning } else { p.soft },
                )
                .text_wrapping(TextWrapping::Wrap)
                .automation_id("direct-status")
                .automation_live_setting(AutomationLiveSetting::Polite)
                .into(),
            );
        }
        let on = self.state.direct.is_some();
        let (caption, message) = match (on, working) {
            (true, false) => ("Turn off", Setting::Direct(false)),
            (false, false) => ("Turn on", Setting::AskDirect),
            (true, true) => ("Turning off", Setting::Direct(false)),
            (false, true) => ("Turning on", Setting::AskDirect),
        };
        let button = parts::button(Kind::Standard, caption, !working)
            .automation_id("direct")
            .automation_name(format!("{caption} connecting without a relay"))
            .on_click(ctx.message(Message::Setting(message)));
        self.row(self.line_of(glyphs::WIFI, words, button.into()))
    }

    fn about_row(&self, ctx: &ViewContext<Self>) -> View {
        let status = match (&self.state.update, self.updating) {
            (Some(version), _) => format!("Version {version} is available."),
            (None, Updating::Latest) => {
                "You're up to date. Closing the window leaves Tether in the tray.".into()
            }
            _ => "Closing the window leaves Tether in the tray.".into(),
        };
        let check = parts::button(
            Kind::Standard,
            if self.updating == Updating::Checking {
                "Checking"
            } else {
                "Check for updates"
            },
            matches!(self.updating, Updating::Idle | Updating::Latest),
        )
        .automation_id("check-updates")
        .on_click(ctx.message(Message::Setting(Setting::CheckForUpdates)));
        self.row(self.line_of(
            glyphs::INFO,
            vec![
                    parts::text(self.about(), self.p.ink).into(),
                    self.note(&status)
                        .automation_id("update-status")
                        .automation_live_setting(AutomationLiveSetting::Polite)
                        .into(),
                ],
            check.into(),
        ))
    }

    fn credits_row(&self, ctx: &ViewContext<Self>) -> View {
        self.row(
            self.line(
                glyphs::LINK,
                "Credits",
                "Open-source code used in Tether",
                parts::button(Kind::Standard, "Show credits", true)
                    .automation_id("open-credits")
                    .on_click(ctx.message(Message::Credits(Crediting::Open)))
                    .into(),
            ),
        )
    }

    pub fn settings_sheet(&self, header: View, page: View) -> View {
        self.sheet(
            header,
            parts::nothing(),
            self.scroll(
                Border::new()
                    .width(self.sheet_width().min(WIDEST))
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .content(page)
                    .into(),
            ),
        )
    }

    pub fn settings(&self, ctx: &ViewContext<Self>) -> View {
        if let Some(credits) = &self.credits {
            return self.credits(ctx, credits);
        }
        let page = parts::down(24.0).automation_id("settings").children(vec![
            self.group("Phone", vec![self.phone_row(ctx), self.relay_rows(ctx)]),
            self.group("Pop-ups and alerts", self.alert_rows(ctx)),
            self.group("General", self.general_rows(ctx)),
            self.group("Testing", vec![self.direct_row(ctx)]),
            self.group("About", vec![self.about_row(ctx), self.credits_row(ctx)]),
        ]);
        self.settings_sheet(self.header("Settings", Vec::new()), page.into())
    }
}
