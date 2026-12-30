use std::{rc::Rc, sync::Arc};

use tether_native_engine::{
    NotificationView,
    preferences::AppRule,
    ui::{
        clock, inbox as lists,
        replies::{Draft, Phase},
        text,
    },
};
use windows_reactor::*;

use crate::{
    glyphs,
    parts::{self, Kind},
    theme::{CLEAR, Palette},
    window::{Message, Window},
};

const ANY_APP: &str = "All apps";

#[derive(Clone, PartialEq)]
struct Look {
    p: Palette,
    compact: bool,
    private: bool,
    can_clear: bool,
    on: Callback<Message>,
}

impl Look {
    fn image(&self) -> f64 {
        if self.compact { 24.0 } else { 36.0 }
    }

    fn gap(&self) -> f64 {
        if self.compact { 10.0 } else { 12.0 }
    }

    fn pad(&self) -> f64 {
        if self.compact { 8.0 } else { 16.0 }
    }

    fn tell(&self, message: Message) -> Callback<()> {
        let on = self.on.clone();
        Callback::new(move |()| on.call(message.clone()))
    }

    fn menu(&self, app: &str, muted: bool) -> Menu {
        let on = self.on.clone();
        let name = app.to_owned();
        Menu::new(
            [
                MenuItem::disabled("name", app),
                MenuItem::item(
                    "mute",
                    if muted {
                        "Unmute pop-ups"
                    } else {
                        "Mute pop-ups"
                    },
                ),
                MenuItem::item("hide", "Hide on this PC"),
            ],
            move |key: Key| {
                let rule = match key.as_str() {
                    Some("mute") if muted => None,
                    Some("mute") => Some(AppRule::Mute),
                    _ => Some(AppRule::Hide),
                };
                on.call(Message::Rule(name.clone(), rule));
            },
        )
    }

    fn more(&self, app: &str, muted: bool, size: f64) -> View {
        let name = format!("Options for {app}");
        parts::icon_button(&self.p, glyphs::MORE, size, &name, true)
            .menu(self.menu(app, muted))
            .tooltip(name)
    }
}

#[derive(Clone, PartialEq)]
struct Entry {
    item: NotificationView,
    when: String,
    draft: Option<Draft>,
    copied: bool,
}

#[derive(Clone, PartialEq)]
struct RowInput {
    entry: Rc<Entry>,
    icon: Option<Arc<[u8]>>,
    muted: bool,
    grouped: bool,
    first: bool,
    look: Look,
}

struct Row {
    over: bool,
    focused: bool,
    field: ElementRef<TextBox>,
}

#[derive(Clone, Copy)]
enum Touch {
    Over(bool),
    Focus(bool),
}

impl Row {
    fn meta(&self, input: &RowInput) -> View {
        let p = &input.look.p;
        let entry = &input.entry.item.notification;
        let titled = !entry.title.is_empty() && !input.look.private;
        let time = parts::mono(&input.entry.when, p.soft)
            .vertical_alignment(VerticalAlignment::Center)
            .automation_help_text(clock::full(entry.time));
        let name = |name: &str, width: f64| -> View {
            parts::strong(name, p.ink)
                .is_text_selection_enabled(true)
                .max_width(width)
                .into()
        };
        if input.grouped {
            parts::across(8.0)
                .children(parts::shown([
                    titled.then(|| name(&entry.title, 420.0)),
                    Some(time.into()),
                ]))
                .into()
        } else {
            Grid::new()
                .columns([GridLength::STAR, GridLength::Auto])
                .column_spacing(8.0)
                .children((
                    parts::across(8.0).children(parts::shown([
                        Some(name(if titled { &entry.title } else { &entry.app }, 360.0)),
                        titled.then(|| {
                            parts::pill(&entry.app, p.sel, p.soft)
                                .vertical_alignment(VerticalAlignment::Center)
                                .into()
                        }),
                    ])),
                    time.grid_column(1),
                ))
                .into()
        }
    }

    fn reply(&self, input: &RowInput, draft: &Draft) -> View {
        let look = &input.look;
        let p = &look.p;
        let key = &input.entry.item.notification.key;
        if draft.phase == Phase::Sent {
            return parts::small(
                format!("Reply handed to {} on your phone.", draft.app),
                p.soft,
            )
            .margin(Thickness::new(0.0, 8.0, 0.0, 0.0))
            .into();
        }
        let sending = draft.phase == Phase::Sending;
        let able = input.entry.item.can_reply;
        let problem = if !draft.problem.is_empty() {
            draft.problem.as_str()
        } else if !sending && !able {
            "You can't reply to this notification right now."
        } else {
            ""
        };
        let ready = !sending && able && !draft.text.trim().is_empty();
        let (on, typed) = (look.on.clone(), key.clone());
        let (keys, target) = (look.on.clone(), key.clone());
        let to = if draft.title.is_empty() {
            &draft.app
        } else {
            &draft.title
        };
        parts::down(8.0)
            .margin(Thickness::new(0.0, 8.0, 0.0, 0.0))
            .children(parts::shown([
                Some(
                    Border::new()
                        .on_preview_key_down(RoutedCallback::new(move |event: KeyEventInfo| {
                            match event.key {
                                VirtualKey::ENTER => keys.call(Message::SendReply(target.clone())),
                                VirtualKey::ESCAPE => {
                                    keys.call(Message::CloseReply(target.clone()))
                                }
                                _ => return false,
                            }
                            true
                        }))
                        .content(
                            Grid::new()
                                .columns([GridLength::STAR, GridLength::Auto])
                                .column_spacing(8.0)
                                .children((
                                    TextBox::new()
                                        .element_ref(&self.field)
                                        .text(&draft.text)
                                        .placeholder_text("Reply")
                                        .automation_name(format!("Reply to {to}"))
                                        .is_enabled(!sending)
                                        .height(36.0)
                                        .on_text_changed(move |text: Rc<str>| {
                                            on.call(Message::EditReply(
                                                typed.clone(),
                                                text.to_string(),
                                            ));
                                        }),
                                    parts::button(
                                        p,
                                        Kind::Quiet,
                                        if sending { "Sending" } else { "Send" },
                                        ready,
                                    )
                                    .grid_column(1)
                                    .on_click(look.tell(Message::SendReply(key.clone()))),
                                )),
                        )
                        .into(),
                ),
                (!problem.is_empty()).then(|| {
                    parts::small(problem, p.warning)
                        .text_wrapping(TextWrapping::Wrap)
                        .automation_live_setting(AutomationLiveSetting::Polite)
                        .into()
                }),
            ]))
            .into()
    }

    fn code(&self, input: &RowInput, code: &str) -> View {
        let look = &input.look;
        let p = &look.p;
        let key = input.entry.item.notification.key.clone();
        let caption = if input.entry.copied {
            format!("Copied {code}")
        } else {
            format!("Copy {code}")
        };
        parts::bare_button(p, Kind::Quiet, true)
            .height(28.0)
            .padding(Thickness::xy(12.0, 0.0))
            .margin(Thickness::new(0.0, 4.0, 0.0, 0.0))
            .horizontal_alignment(HorizontalAlignment::Left)
            .automation_name(&caption)
            .automation_live_setting(AutomationLiveSetting::Polite)
            .on_click(look.tell(Message::CopyCode(key, code.to_owned())))
            .content(parts::across(8.0).children((
                parts::icon(glyphs::COPY, 16.0, p.soft),
                parts::label(&caption, p.ink),
            )))
            .into()
    }

    fn actions(&self, input: &RowInput) -> View {
        let look = &input.look;
        let p = &look.p;
        let entry = &input.entry.item.notification;
        let size = if look.compact { 24.0 } else { 32.0 };
        let reply = input.entry.item.can_reply.then(|| {
            parts::icon_button(p, glyphs::REPLY, size, "Reply", true)
                .on_click(look.tell(Message::OpenReply(entry.key.clone())))
                .tooltip("Reply")
        });
        let name = "Dismiss on PC and phone";
        Border::new()
            .background(p.card)
            .corner_radius(6.0)
            .padding(2.0)
            .horizontal_alignment(HorizontalAlignment::Right)
            .vertical_alignment(VerticalAlignment::Top)
            .margin(if look.compact { -6.0 } else { -8.0 })
            .opacity(if self.over || self.focused { 1.0 } else { 0.0 })
            .content(
                parts::across(2.0).children(parts::shown([
                    reply,
                    Some(look.more(&entry.app, input.muted, size)),
                    Some(
                        parts::icon_button(p, glyphs::CLOSE, size, name, look.can_clear)
                            .on_click(
                                look.tell(Message::Dismiss(vec![(entry.key.clone(), entry.time)])),
                            )
                            .tooltip(name),
                    ),
                ])),
            )
            .into()
    }
}

impl Component for Row {
    type Input = RowInput;
    type Message = Touch;

    fn create(_: &RowInput, _: &ComponentContext<Self>) -> Self {
        Self {
            over: false,
            focused: false,
            field: ElementRef::new(),
        }
    }

    fn update(&mut self, touch: Touch, _: &ComponentContext<Self>) {
        match touch {
            Touch::Over(over) => self.over = over,
            Touch::Focus(focused) => self.focused = focused,
        }
    }

    fn view(&self, input: &RowInput, ctx: &mut ViewContext<Self>) -> View {
        let look = &input.look;
        let p = &look.p;
        let entry = &input.entry.item.notification;
        let replying = input.entry.draft.is_some();
        let field = self.field.clone();
        ctx.use_effect("reply", replying, move || {
            if replying {
                let _ = field.request_focus();
            }
            None
        });
        let words = parts::down(if look.compact { 0.0 } else { 4.0 }).children(parts::shown([
            Some(self.meta(input)),
            Some(
                parts::text(&entry.text, p.soft)
                    .is_text_selection_enabled(!look.private)
                    .automation_name(&entry.text)
                    .into(),
            ),
            input
                .entry
                .item
                .code
                .as_ref()
                .map(|code| self.code(input, code)),
            input
                .entry
                .draft
                .as_ref()
                .map(|draft| self.reply(input, draft)),
        ]));
        let content: View = if input.grouped {
            words.into()
        } else {
            Grid::new()
                .columns([GridLength::Auto, GridLength::STAR])
                .column_spacing(look.gap())
                .children((
                    parts::logo(p, &entry.app, input.icon.as_ref(), look.image()),
                    words.grid_column(1),
                ))
                .into()
        };
        let row = if input.grouped {
            let gap = if look.compact { 4.0 } else { 12.0 };
            Border::new()
                .background(p.card)
                .border_brush(p.line)
                .border_thickness(Thickness::new(
                    0.0,
                    if input.first { 0.0 } else { 1.0 },
                    0.0,
                    0.0,
                ))
                .margin(Thickness::new(
                    0.0,
                    if input.first { 0.0 } else { gap },
                    0.0,
                    0.0,
                ))
                .padding(Thickness::new(
                    0.0,
                    if input.first { 0.0 } else { gap },
                    0.0,
                    0.0,
                ))
        } else {
            parts::card(p).padding(look.pad())
        };
        row.on_pointer_entered(ctx.callback(|_: PointerEventInfo| Touch::Over(true)))
            .on_pointer_exited(ctx.callback(|_: PointerEventInfo| Touch::Over(false)))
            .on_got_focus(ctx.callback(|_: FocusEventInfo| Touch::Focus(true)))
            .on_lost_focus(ctx.callback(|_: FocusEventInfo| Touch::Focus(false)))
            .content(Grid::new().children((content, self.actions(input))))
            .menu(look.menu(&entry.app, input.muted))
    }
}

#[derive(Clone, PartialEq)]
struct Group {
    app: String,
    entries: Vec<Rc<Entry>>,
    icon: Option<Arc<[u8]>>,
    muted: bool,
    collapsed: bool,
}

fn group_card(group: &Group, look: &Look) -> View {
    let p = &look.p;
    let row = |entry: &Rc<Entry>, grouped: bool, first: bool| {
        component::<Row>(
            entry.item.notification.key.as_str(),
            RowInput {
                entry: entry.clone(),
                icon: group.icon.clone().filter(|_| !grouped),
                muted: group.muted,
                grouped,
                first,
                look: look.clone(),
            },
        )
    };
    if let [only] = group.entries.as_slice() {
        return Border::new().content(row(only, false, true)).into();
    }
    let clear = group
        .entries
        .iter()
        .map(|entry| {
            let entry = &entry.item.notification;
            (entry.key.clone(), entry.time)
        })
        .collect();
    let chevron = Border::new()
        .width(18.0)
        .height(18.0)
        .margin(Thickness::new(-4.0, 0.0, 0.0, 0.0))
        .content(parts::icon(glyphs::CHEVRON, 18.0, p.soft))
        .opacity(if group.collapsed { 0.6 } else { 1.0 });
    let heading = Grid::new()
        .columns([GridLength::STAR, GridLength::Auto, GridLength::Auto])
        .column_spacing(4.0)
        .children((
            parts::bare_button(p, Kind::Bare, true)
                .padding(0.0)
                .horizontal_alignment(HorizontalAlignment::Stretch)
                .horizontal_content_alignment(HorizontalAlignment::Left)
                .automation_name(format!(
                    "{}, {} notifications, {}",
                    group.app,
                    group.entries.len(),
                    if group.collapsed {
                        "collapsed"
                    } else {
                        "expanded"
                    }
                ))
                .on_click(look.tell(Message::ToggleApp(group.app.clone())))
                .content(
                    parts::across(look.gap()).children((
                        parts::logo(p, &group.app, group.icon.as_ref(), look.image()),
                        parts::strong(&group.app, p.ink)
                            .max_width(360.0)
                            .vertical_alignment(VerticalAlignment::Center),
                        Border::new()
                            .background(p.sel)
                            .corner_radius(10.0)
                            .min_width(20.0)
                            .margin(Thickness::new(-4.0, 0.0, 0.0, 0.0))
                            .padding(Thickness::xy(6.0, 2.0))
                            .vertical_alignment(VerticalAlignment::Center)
                            .content(
                                parts::small(group.entries.len().to_string(), p.ink)
                                    .horizontal_alignment(HorizontalAlignment::Center),
                            ),
                        chevron,
                    )),
                ),
            Border::new()
                .grid_column(1)
                .content(look.more(&group.app, group.muted, 32.0)),
            parts::bare_button(p, Kind::Bare, look.can_clear)
                .grid_column(2)
                .height(32.0)
                .padding(Thickness::xy(12.0, 0.0))
                .on_click(look.tell(Message::Dismiss(clear)))
                .content(parts::label("Clear group", p.soft))
                .tooltip("Clear these notifications on PC and phone"),
        ))
        .menu(look.menu(&group.app, group.muted));
    let entries = parts::when(!group.collapsed, || {
        StackPanel::new()
            .margin(Thickness::new(
                look.image() + look.gap(),
                look.pad(),
                0.0,
                0.0,
            ))
            .keyed_children(
                group
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(index, entry)| row(entry, true, index == 0).keyed()),
            )
            .into()
    });
    parts::card(p)
        .padding(look.pad())
        .content(StackPanel::new().children((heading, entries)))
        .into()
}

impl Window {
    pub fn notifications(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let state = &self.state;
        let layout = self.session.layout.borrow();
        let kept = self.session.kept.borrow();
        let now = clock::now();
        let matches = lists::matching(
            &state.notifications,
            &self.search,
            self.app_filter.as_deref(),
        );
        let filtered = !self.search.trim().is_empty() || self.app_filter.is_some();
        let look = Look {
            p: *p,
            compact: layout.compact,
            private: self.private(),
            can_clear: state.can_clear,
            on: ctx.forward(),
        };

        let (sync, warn) = text::sync(state, now);
        let everything = matches.iter().map(|item| {
            let entry = &item.notification;
            (entry.key.clone(), entry.time)
        });
        let header = self.header(
            glyphs::BELL,
            "Notifications",
            vec![
                parts::mono(sync, if warn { p.warning } else { p.soft })
                    .text_trimming(TextTrimming::CharacterEllipsis)
                    .vertical_alignment(VerticalAlignment::Center)
                    .automation_id("sync")
                    .automation_live_setting(AutomationLiveSetting::Polite)
                    .into(),
                parts::icon_button(
                    p,
                    glyphs::REFRESH,
                    36.0,
                    "Refresh notifications",
                    text::can_refresh(state),
                )
                .content(parts::icon(glyphs::REFRESH, 20.0, p.soft))
                .on_click(ctx.message(Message::Refresh))
                .tooltip("Refresh notifications"),
                parts::button(
                    p,
                    Kind::Quiet,
                    if filtered {
                        "Clear results"
                    } else {
                        "Clear all"
                    },
                    state.can_clear && !matches.is_empty(),
                )
                .automation_id("clear-all")
                .on_click(ctx.message(Message::Dismiss(everything.collect())))
                .tooltip("Clear these notifications on this PC and your phone"),
            ],
        );

        let mut groups: Vec<Group> = Vec::new();
        let sets = if layout.group {
            lists::groups(&matches)
        } else {
            matches.iter().map(|item| vec![*item]).collect()
        };
        for set in sets {
            let app = set[0].notification.app.clone();
            groups.push(Group {
                entries: set
                    .into_iter()
                    .map(|item| {
                        Rc::new(Entry {
                            item: item.clone(),
                            when: clock::when(item.notification.time, now),
                            draft: kept.replies.get(&item.notification.key).cloned(),
                            copied: self.copied_code.as_ref().is_some_and(|(key, code)| {
                                *key == item.notification.key && item.code.as_ref() == Some(code)
                            }),
                        })
                    })
                    .collect(),
                icon: state.icons.get(&app).cloned(),
                muted: state.preferences.apps.get(&app) == Some(&AppRule::Mute),
                collapsed: kept.collapsed_apps.contains(&app),
                app,
            });
        }

        let list: View = if groups.is_empty() && filtered {
            parts::centred(
                p,
                "No matching notifications",
                "",
                parts::button(p, Kind::Quiet, "Clear filters", true)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .on_click(ctx.message(Message::ClearFilters))
                    .into(),
            )
        } else if groups.is_empty() {
            parts::centred(
                p,
                "No notifications yet",
                "New ones from the apps you chose on your phone show up here.",
                parts::nothing(),
            )
        } else {
            let side = self.side();
            let gap = if layout.compact { 4.0 } else { 12.0 };
            ScrollViewer::new()
                .content(
                    StackPanel::new()
                        .spacing(gap)
                        .width(self.sheet_width())
                        .horizontal_alignment(HorizontalAlignment::Left)
                        .margin(Thickness::new(side, 4.0, side, 24.0))
                        .automation_name("Notifications")
                        .automation_id("notifications")
                        .keyed_children(groups.iter().map(|group| {
                            let key = if layout.group {
                                format!("app {}", group.app)
                            } else {
                                group.entries[0].item.notification.key.clone()
                            };
                            keyed(key, group_card(group, &look))
                        })),
                )
                .into()
        };

        Grid::new()
            .rows([GridLength::Auto, GridLength::Auto, GridLength::STAR])
            .children((
                header,
                Border::new().grid_row(1).content(self.notification_tools(
                    ctx,
                    layout.group,
                    layout.compact,
                )),
                Border::new().grid_row(2).content(list),
            ))
            .into()
    }

    pub fn search_field(
        &self,
        value: &str,
        placeholder: &str,
        name: &str,
        on: Callback<Rc<str>>,
    ) -> View {
        let private = self.private();
        let field = TextBox::new()
            .text(value)
            .placeholder_text(if private {
                "Privacy mode on"
            } else {
                placeholder
            })
            .is_enabled(!private)
            .height(36.0)
            .padding(Thickness::new(38.0, 8.0, 12.0, 6.0))
            .automation_name(name)
            .element_ref(&self.search_box)
            .on_text_changed(on);
        Grid::new()
            .children((
                field,
                parts::icon(glyphs::SEARCH, 18.0, self.p.soft)
                    .horizontal_alignment(HorizontalAlignment::Left)
                    .margin(Thickness::new(12.0, 0.0, 0.0, 0.0)),
            ))
            .tooltip(if private {
                "Search is paused in privacy mode".into()
            } else {
                format!("{name} (Ctrl+F)")
            })
    }

    fn notification_tools(&self, ctx: &ViewContext<Self>, group: bool, compact: bool) -> View {
        let p = &self.p;
        let apps = lists::apps(&self.state.notifications, self.app_filter.as_deref());
        let chosen = self
            .app_filter
            .as_ref()
            .and_then(|app| apps.iter().position(|name| name == app))
            .map_or(0, |index| index + 1);
        let names: Vec<String> = std::iter::once(ANY_APP.to_owned())
            .chain(apps.iter().cloned())
            .collect();
        let (top, bottom) = if self.short() {
            (12.0, 8.0)
        } else {
            (16.0, 12.0)
        };
        let options = "More notification options";
        Grid::new()
            .columns([
                GridLength::STAR,
                GridLength::Auto,
                GridLength::Auto,
                GridLength::Auto,
            ])
            .column_spacing(if self.narrow() { 8.0 } else { 12.0 })
            .margin(Thickness::new(self.side(), top, self.side(), bottom))
            .children((
                self.search_field(
                    &self.search,
                    "Search notifications",
                    "Search notifications",
                    ctx.callback(|text: Rc<str>| Message::Search(text.to_string())),
                ),
                ComboBox::new()
                    .grid_column(1)
                    .min_width(120.0)
                    .max_width(200.0)
                    .height(36.0)
                    .automation_name("Filter by app")
                    .items_source(names)
                    .selected_index(chosen)
                    .on_selection_changed(ctx.callback(move |index: Option<usize>| {
                        Message::AppFilter(
                            index
                                .and_then(|index| index.checked_sub(1))
                                .and_then(|index| apps.get(index).cloned()),
                        )
                    })),
                parts::bare_button(p, Kind::Quiet, true)
                    .background(if group { p.raised } else { CLEAR })
                    .grid_column(2)
                    .height(36.0)
                    .padding(Thickness::xy(12.0, 0.0))
                    .automation_name(if group {
                        "Group by app, on"
                    } else {
                        "Group by app, off"
                    })
                    .automation_id("group")
                    .on_click(ctx.message(Message::ToggleGroup))
                    .content(parts::across(8.0).children((
                        parts::icon(glyphs::GROUP, 18.0, if group { p.act } else { p.soft }),
                        parts::label("Group", if group { p.ink } else { p.soft }),
                    ))),
                Border::new().grid_column(3).content(
                    parts::icon_button(p, glyphs::MORE_VERT, 36.0, options, true)
                        .content(parts::icon(glyphs::MORE_VERT, 20.0, p.soft))
                        .menu(Menu::new(
                            [MenuItem::item(
                                "compact",
                                if compact {
                                    "✓ Compact notifications"
                                } else {
                                    "Compact notifications"
                                },
                            )],
                            ctx.callback(|_: Key| Message::ToggleCompact),
                        ))
                        .tooltip(options),
                ),
            ))
            .into()
    }
}
