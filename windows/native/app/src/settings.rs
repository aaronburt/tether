use std::time::Duration;

use tether_native_engine::{
    self as engine, Edition,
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

#[derive(Clone, Debug, PartialEq)]
pub enum Setting {
    Mute(bool),
    Alerts(AlertSettings),
    Dnd(bool),
    Clipboard(bool),
    Autostart(bool),
    AskUnpair,
    Answer(bool),
    UnpairDone(Result<(), String>),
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

    fn about(&self) -> String {
        let identity = self.session.app.identity();
        let own = format!("{} {}", identity.name, env!("TETHER_VERSION"));
        match identity.edition {
            Edition::Beside => format!("{own} (native), matching Tether {}", self.state.version),
            Edition::Replacing => own,
        }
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

    pub fn leaving_dialog(&self, ctx: &ViewContext<Self>) -> ContentDialog {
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

    fn line(&self, glyph: &str, words: Vec<View>, control: View) -> Grid {
        Grid::new()
            .columns([GridLength::Auto, GridLength::STAR, GridLength::Auto])
            .column_spacing(16.0)
            .children((
                parts::icon(glyph, 20.0, self.p.soft),
                parts::down(0.0)
                    .grid_column(1)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children(words),
                Border::new()
                    .grid_column(2)
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(control),
            ))
    }

    fn row(&self, glyph: &str, words: Vec<View>, control: View) -> View {
        parts::card(&self.p)
            .padding(Thickness::xy(16.0, 14.0))
            .content(self.line(glyph, words, control))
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
        ToggleSwitch::new()
            .is_on(on)
            .is_enabled(enabled)
            .min_width(0.0)
            .width(40.0)
            .on_content(parts::nothing())
            .off_content(parts::nothing())
            .automation_id(id)
            .automation_name(name)
            .on_toggled(ctx.callback(move |on| Message::Setting(message(on))))
            .into()
    }

    pub fn group(&self, name: &str, rows: Vec<View>) -> View {
        parts::down(8.0)
            .children((
                parts::strong(name, self.p.ink)
                    .automation_heading_level(AutomationHeadingLevel::Level2),
                parts::down(4.0).children(rows),
            ))
            .into()
    }

    fn relay_card(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let state = &self.state;
        let relay = state.relay.as_deref().unwrap_or_default();
        let detail = text::detail(state);
        let heading = Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .column_spacing(12.0)
            .children((
                parts::strong(text::relay(state.link), p.ink),
                Border::new()
                    .grid_column(1)
                    .content(parts::when(!detail.is_empty(), || {
                        parts::pill(&detail, p.sel, p.soft).into()
                    })),
            ));
        let words = vec![
            heading.into(),
            parts::mono(relay, p.ink)
                .is_text_selection_enabled(true)
                .into(),
            parts::when(relay.to_lowercase().starts_with("ws://"), || {
                parts::note("This relay uses ws://, which sends your channel token unencrypted. Use wss:// outside a trusted LAN. Notifications and calls stay encrypted by Noise.", p.warning).into()
            }),
            parts::note(
                "To use a different relay, unpair and paste a setup key from it.",
                p.soft,
            )
            .into(),
        ];
        let secured = self.secured();
        let uptime = state.uptime_ms.filter(|_| secured).map(|shown| {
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
        let reading = |column, name: &str, value: String| {
            parts::down(4.0)
                .grid_column(column)
                .children((parts::small(name, p.soft), parts::heading(value, p.ink)))
        };
        let (access, warn) = text::access(state);
        let missing = text::unavailable(state);
        let check = "Check notification access";
        let rule = || {
            Border::new()
                .border_brush(p.line)
                .border_thickness(Thickness::new(0.0, 1.0, 0.0, 0.0))
        };
        parts::card(p)
            .content(
                parts::down(0.0).children((
                    Border::new()
                        .padding(Thickness::xy(16.0, 14.0))
                        .content(self.line(glyphs::HUB, words, parts::nothing())),
                    rule().padding(Thickness::xy(16.0, 14.0)).content(
                        parts::down(12.0).children((
                            Grid::new()
                                .columns([GridLength::STAR, GridLength::STAR, GridLength::STAR])
                                .column_spacing(16.0)
                                .children((
                                    reading(
                                        0,
                                        "Relay latency",
                                        text::latency(state.relay_latency_ms),
                                    ),
                                    reading(1, "Link uptime", uptime.unwrap_or_else(|| "—".into())),
                                    reading(2, "Last sync", last),
                                )),
                            rule().padding(Thickness::new(0.0, 8.0, 0.0, 0.0)).content(
                                Grid::new()
                                    .columns([GridLength::STAR, GridLength::Auto])
                                    .column_spacing(12.0)
                                    .children((
                                        parts::down(0.0)
                                            .vertical_alignment(VerticalAlignment::Center)
                                            .children((
                                                parts::note(
                                                    access,
                                                    if warn { p.warning } else { p.soft },
                                                )
                                                .automation_live_setting(
                                                    AutomationLiveSetting::Polite,
                                                ),
                                                parts::when(!missing.is_empty(), || {
                                                    parts::note(&missing, p.soft).into()
                                                }),
                                            )),
                                        Border::new().grid_column(1).content(
                                            parts::icon_button(
                                                p,
                                                glyphs::REFRESH,
                                                36.0,
                                                check,
                                                text::can_refresh(state),
                                            )
                                            .on_click(ctx.message(Message::Refresh))
                                            .tooltip("Refresh notifications to check access"),
                                        ),
                                    )),
                            ),
                        )),
                    ),
                )),
            )
            .into()
    }

    fn alert_rows(&self, ctx: &ViewContext<Self>) -> Vec<View> {
        let p = &self.p;
        let state = &self.state;
        let alerts = state.preferences.alerts;
        let tick = |name: &str, on: bool, change: fn(&mut AlertSettings, bool)| -> View {
            CheckBox::new()
                .is_checked(Some(on))
                .min_width(0.0)
                .automation_name(format!("Battery alert at {name}"))
                .on_is_checked_changed(ctx.callback(move |checked: Option<bool>| {
                    let mut next = alerts;
                    change(&mut next, checked == Some(true));
                    Message::Setting(Setting::Alerts(next))
                }))
                .content(parts::mono(name, p.ink))
                .into()
        };
        let delay = DELAYS
            .iter()
            .position(|(minutes, _)| *minutes == alerts.disconnect_minutes)
            .unwrap_or(0);
        vec![
            self.row(
                glyphs::BELL_OFF,
                vec![
                    parts::strong("Mute pop-ups", p.ink).into(),
                    parts::when(state.paused, || {
                        parts::note("Pop-ups are temporarily muted from the tray.", p.soft).into()
                    }),
                    parts::note(
                        "Notifications still appear in the list, without Windows toast pop-ups.",
                        p.soft,
                    )
                    .into(),
                ],
                self.switch(
                    ctx,
                    "Mute pop-ups",
                    "mute-popups",
                    state.preferences.muted,
                    true,
                    Setting::Mute,
                ),
            ),
            self.row(
                glyphs::BATTERY,
                vec![
                    parts::strong("Battery alerts", p.ink).into(),
                    parts::note(
                        "Get a pop-up at 15% when low or at 80% and 100% when charging.",
                        p.soft,
                    )
                    .into(),
                ],
                parts::across(16.0)
                    .children((
                        tick("15%", alerts.low, |alerts, on| alerts.low = on),
                        tick("80%", alerts.charged, |alerts, on| alerts.charged = on),
                        tick("100%", alerts.full, |alerts, on| alerts.full = on),
                    ))
                    .into(),
            ),
            self.row(
                glyphs::UNLINKED,
                vec![
                    parts::strong("Phone disconnected", p.ink).into(),
                    parts::note(
                        "Get a pop-up if the phone stays disconnected for this long.",
                        p.soft,
                    )
                    .into(),
                ],
                ComboBox::new()
                    .min_width(130.0)
                    .height(36.0)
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
                    }))
                    .into(),
            ),
            parts::when(state.preferences.muted || state.paused, || {
                parts::note("Phone alerts are paused while pop-ups are muted.", p.soft)
                    .margin(Thickness::new(0.0, 4.0, 0.0, 0.0))
                    .into()
            }),
        ]
    }

    fn app_rows(&self, ctx: &ViewContext<Self>) -> Vec<View> {
        let p = &self.p;
        let mut rows = vec![self.row(
            glyphs::APPS,
            vec![parts::note("Right-click a notification to mute or hide it here. Apps with the same name share a setting.", p.soft).into()],
            parts::nothing(),
        )];
        rows.extend(self.state.preferences.apps.iter().map(|(app, rule)| {
            let note = match rule {
                AppRule::Mute => "Pop-ups muted",
                AppRule::Hide => "Hidden",
            };
            parts::card(p)
                .padding(Thickness::xy(16.0, 14.0))
                .content(
                    Grid::new()
                        .columns([GridLength::STAR, GridLength::Auto])
                        .column_spacing(16.0)
                        .children((
                            parts::down(0.0)
                                .children((parts::strong(app, p.ink), parts::note(note, p.soft))),
                            parts::button(p, Kind::Quiet, "Restore", true)
                                .grid_column(1)
                                .automation_name(format!("Restore {app}"))
                                .on_click(ctx.message(Message::Rule(app.clone(), None))),
                        )),
                )
                .into()
        }));
        rows
    }

    pub fn settings_sheet(&self, page: View) -> ScrollViewer {
        ScrollViewer::new().content(
            Border::new()
                .width(self.sheet_width())
                .margin(Thickness::xy(self.side(), 24.0))
                .horizontal_alignment(HorizontalAlignment::Left)
                .content(page),
        )
    }

    pub fn settings(&self, ctx: &ViewContext<Self>) -> View {
        if let Some(credits) = &self.credits {
            return self.credits(ctx, credits);
        }
        let p = &self.p;
        let state = &self.state;
        let working = self.leaving == Leaving::Working;
        let dnd = &state.dnd;
        let phone = self.row(
            glyphs::PHONE,
            vec![
                parts::strong(
                    if state.paired {
                        "Your phone is paired"
                    } else {
                        "No phone paired yet"
                    },
                    p.ink,
                )
                .into(),
                parts::note(
                    if state.paired {
                        "Unpair to stop receiving its notifications."
                    } else {
                        "Unpair to start again with a new setup key."
                    },
                    p.soft,
                )
                .into(),
            ],
            parts::button(
                p,
                Kind::Danger,
                if working { "Unpairing" } else { "Unpair" },
                !working,
            )
            .automation_id("unpair")
            .on_click(ctx.message(Message::Setting(Setting::AskUnpair)))
            .into(),
        );
        let quiet = self.row(
            glyphs::DND,
            vec![
                parts::strong("Do not disturb", p.ink).into(),
                parts::note(text::dnd(state), p.soft)
                    .automation_live_setting(AutomationLiveSetting::Polite)
                    .into(),
            ],
            self.switch(
                ctx,
                "Do not disturb",
                "dnd-toggle",
                dnd.on,
                self.secured() && dnd.available && (!dnd.on || dnd.can_turn_off),
                Setting::Dnd,
            ),
        );
        let clipboard = self.row(
            glyphs::COPY,
            vec![
                parts::strong("Sync clipboard", p.ink).into(),
                parts::note(text::clipboard(state), p.soft)
                    .automation_id("clipboard-status")
                    .automation_live_setting(AutomationLiveSetting::Polite)
                    .into(),
            ],
            self.switch(
                ctx,
                "Sync clipboard",
                "clipboard",
                state.preferences.clipboard,
                true,
                Setting::Clipboard,
            ),
        );
        let startup = self.row(
            glyphs::POWER,
            vec![
                parts::strong("Start with Windows", p.ink).into(),
                parts::note("Starts minimized in the tray when you sign in.", p.soft).into(),
            ],
            self.switch(
                ctx,
                "Start with Windows",
                "autostart",
                state.autostart,
                true,
                Setting::Autostart,
            ),
        );
        let about = self.row(
            glyphs::INFO,
            vec![
                parts::strong(self.about(), p.ink).into(),
                parts::note(
                    match (&state.update, self.updating) {
                        (Some(version), _) => format!("Version {version} is available."),
                        (None, Updating::Latest) => "You're up to date.".into(),
                        _ => "Closing the window leaves Tether in the tray.".into(),
                    },
                    p.soft,
                )
                .automation_id("update-status")
                .automation_live_setting(AutomationLiveSetting::Polite)
                .into(),
            ],
            parts::button(
                p,
                Kind::Primary,
                if self.updating == Updating::Checking {
                    "Checking"
                } else {
                    "Check for updates"
                },
                matches!(self.updating, Updating::Idle | Updating::Latest),
            )
            .automation_id("check-updates")
            .on_click(ctx.message(Message::Setting(Setting::CheckForUpdates)))
            .into(),
        );
        let credits = self.row(
            glyphs::APPS,
            vec![
                parts::strong("Credits", p.ink).into(),
                parts::note("The projects whose code Tether uses.", p.soft).into(),
            ],
            parts::button(p, Kind::Quiet, "Show credits", true)
                .automation_id("open-credits")
                .on_click(ctx.message(Message::Credits(Crediting::Open)))
                .into(),
        );
        let page = parts::down(24.0).automation_id("settings").children(vec![
            self.group("Phone", vec![phone]),
            self.group("Relay & connection", vec![self.relay_card(ctx)]),
            self.group("Pop-ups & phone alerts", self.alert_rows(ctx)),
            self.group("Apps on this PC", self.app_rows(ctx)),
            self.group("Clipboard", vec![clipboard]),
            self.group("Do not disturb & startup", vec![quiet, startup]),
            self.group("About", vec![about, credits]),
        ]);
        Grid::new()
            .rows([GridLength::Auto, GridLength::STAR])
            .children((
                self.header(glyphs::GEAR, "Settings", Vec::new()),
                self.settings_sheet(page.into()).grid_row(1),
            ))
            .into()
    }
}
