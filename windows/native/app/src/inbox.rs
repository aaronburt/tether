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
const ANY_APP_WIDTH: f64 = 112.0;
const HEADER_WITHOUT_SEARCH: f64 = 564.0;
const SEARCH: (f64, f64) = (96.0, 240.0);

#[derive(Clone, PartialEq)]
struct Look {
    p: Palette,
    compact: bool,
    private: bool,
    can_clear: bool,
    on: Callback<Message>,
}

impl Look {
    fn pad(&self) -> Thickness {
        if self.compact {
            Thickness::xy(15.0, 5.0)
        } else {
            Thickness::xy(15.0, 11.0)
        }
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

    fn more(&self, app: &str, muted: bool) -> View {
        let name = format!("Options for {app}");
        parts::icon_button(glyphs::MORE, &name, true)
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
    look: Look,
}

#[derive(Clone, Copy, Default)]
struct Touched {
    over: bool,
    focused: bool,
}

impl Touched {
    fn feel(&mut self, touch: Touch) {
        match touch {
            Touch::Over(over) => self.over = over,
            Touch::Focus(focused) => self.focused = focused,
        }
    }

    fn shown(self) -> f64 {
        f64::from(u8::from(self.over || self.focused))
    }
}

fn felt<T: Component<Message = Touch>>(part: Border, ctx: &ViewContext<T>) -> Border {
    part.on_pointer_entered(ctx.callback(|_: PointerEventInfo| Touch::Over(true)))
        .on_pointer_exited(ctx.callback(|_: PointerEventInfo| Touch::Over(false)))
        .on_got_focus(ctx.callback(|_: FocusEventInfo| Touch::Focus(true)))
        .on_lost_focus(ctx.callback(|_: FocusEventInfo| Touch::Focus(false)))
}

struct Row {
    touched: Touched,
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
        let time = parts::caption(&input.entry.when, p.soft)
            .opacity(1.0 - self.touched.shown())
            .horizontal_alignment(HorizontalAlignment::Right)
            .automation_help_text(clock::full(entry.time));
        let words: View = if titled {
            parts::strong(&entry.title, p.ink)
                .is_text_selection_enabled(true)
                .into()
        } else {
            self.body(input).into()
        };
        Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .column_spacing(12.0)
            .children((
                words,
                Border::new()
                    .grid_column(1)
                    .min_width(self.room_for_actions(input))
                    .margin(Thickness::new(0.0, 3.0, 0.0, 0.0))
                    .content(time),
            ))
            .into()
    }

    fn body(&self, input: &RowInput) -> TextBlock {
        let entry = &input.entry.item.notification;
        parts::text(&entry.text, input.look.p.soft)
            .is_text_selection_enabled(!input.look.private)
            .automation_name(&entry.text)
    }

    fn room_for_actions(&self, input: &RowInput) -> f64 {
        if input.entry.item.can_reply {
            100.0
        } else {
            64.0
        }
    }

    fn reply(&self, input: &RowInput, draft: &Draft) -> View {
        let look = &input.look;
        let p = &look.p;
        let key = &input.entry.item.notification.key;
        if draft.phase == Phase::Sent {
            return parts::caption(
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
                                        .on_text_changed(move |text: Rc<str>| {
                                            on.call(Message::EditReply(
                                                typed.clone(),
                                                text.to_string(),
                                            ));
                                        }),
                                    parts::labelled_button(
                                        Kind::Accent,
                                        glyphs::SEND,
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
                    parts::caption(problem, p.warning)
                        .text_wrapping(TextWrapping::Wrap)
                        .automation_live_setting(AutomationLiveSetting::Polite)
                        .into()
                }),
            ]))
            .into()
    }

    fn code(&self, input: &RowInput, code: &str) -> View {
        let look = &input.look;
        let key = input.entry.item.notification.key.clone();
        let caption = if input.entry.copied {
            format!("Copied {code}")
        } else {
            format!("Copy {code}")
        };
        parts::labelled_button(Kind::Standard, glyphs::COPY, &caption, true)
            .margin(Thickness::new(0.0, 8.0, 0.0, 0.0))
            .horizontal_alignment(HorizontalAlignment::Left)
            .automation_live_setting(AutomationLiveSetting::Polite)
            .on_click(look.tell(Message::CopyCode(key, code.to_owned())))
            .into()
    }

    fn actions(&self, input: &RowInput) -> View {
        let look = &input.look;
        let entry = &input.entry.item.notification;
        let reply = input.entry.item.can_reply.then(|| {
            parts::icon_button(glyphs::REPLY, "Reply", true)
                .on_click(look.tell(Message::OpenReply(entry.key.clone())))
                .tooltip("Reply")
        });
        let name = "Dismiss on PC and phone";
        parts::across(0.0)
            .horizontal_alignment(HorizontalAlignment::Right)
            .vertical_alignment(VerticalAlignment::Top)
            .margin(Thickness::new(0.0, -6.0, -8.0, -6.0))
            .opacity(self.touched.shown())
            .children(parts::shown([
                reply,
                Some(look.more(&entry.app, input.muted)),
                Some(
                    parts::icon_button(glyphs::CLOSE, name, look.can_clear)
                        .on_click(
                            look.tell(Message::Dismiss(vec![(entry.key.clone(), entry.time)])),
                        )
                        .tooltip(name),
                ),
            ]))
            .into()
    }
}

impl Component for Row {
    type Input = RowInput;
    type Message = Touch;

    fn create(_: &RowInput, _: &ComponentContext<Self>) -> Self {
        Self {
            touched: Touched::default(),
            field: ElementRef::new(),
        }
    }

    fn update(&mut self, touch: Touch, _: &ComponentContext<Self>) {
        self.touched.feel(touch);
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
        let titled = !entry.title.is_empty() && !look.private;
        let words = parts::down(0.0).children(parts::shown([
            (!input.grouped).then(|| {
                parts::across(8.0)
                    .margin(Thickness::new(0.0, 0.0, 0.0, 4.0))
                    .children((
                        parts::logo(p, &entry.app, input.icon.as_ref(), 16.0),
                        parts::caption(&entry.app, p.soft),
                    ))
                    .into()
            }),
            Some(self.meta(input)),
            titled.then(|| self.body(input).into()),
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
        felt(parts::card(p).padding(look.pad()), ctx)
            .content(Grid::new().children((words, self.actions(input))))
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

#[derive(Clone, PartialEq)]
struct HeadingInput {
    group: Group,
    look: Look,
}

struct Heading {
    touched: Touched,
}

impl Component for Heading {
    type Input = HeadingInput;
    type Message = Touch;

    fn create(_: &HeadingInput, _: &ComponentContext<Self>) -> Self {
        Self {
            touched: Touched::default(),
        }
    }

    fn update(&mut self, touch: Touch, _: &ComponentContext<Self>) {
        self.touched.feel(touch);
    }

    fn view(&self, input: &HeadingInput, ctx: &mut ViewContext<Self>) -> View {
        let HeadingInput { group, look } = input;
        let p = &look.p;
        let count = group.entries.len();
        let clear = group
            .entries
            .iter()
            .map(|entry| {
                let entry = &entry.item.notification;
                (entry.key.clone(), entry.time)
            })
            .collect();
        let dismiss = format!("Clear {} on PC and phone", group.app);
        let fold = parts::plain_button(Kind::Subtle, true)
            .height(32.0)
            .padding(Thickness::xy(4.0, 0.0))
            .margin(Thickness::new(-4.0, 0.0, 0.0, 0.0))
            .horizontal_alignment(HorizontalAlignment::Left)
            .automation_name(format!(
                "{}, {count} {}, {}",
                group.app,
                if count == 1 {
                    "notification"
                } else {
                    "notifications"
                },
                if group.collapsed {
                    "collapsed"
                } else {
                    "expanded"
                }
            ))
            .on_click(look.tell(Message::ToggleApp(group.app.clone())))
            .content(
                parts::across(8.0).children(parts::shown([
                    Some(parts::middle(parts::logo(
                        p,
                        &group.app,
                        group.icon.as_ref(),
                        20.0,
                    ))),
                    Some(
                        parts::strong(&group.app, p.ink)
                            .max_width(360.0)
                            .vertical_alignment(VerticalAlignment::Center)
                            .into(),
                    ),
                    (count > 1).then(|| {
                        parts::line(count.to_string(), p.soft)
                            .vertical_alignment(VerticalAlignment::Center)
                            .into()
                    }),
                    Some(
                        parts::icon(
                            if group.collapsed {
                                glyphs::CHEVRON
                            } else {
                                glyphs::CHEVRON_UP
                            },
                            10.0,
                            p.soft,
                        )
                        .opacity(if group.collapsed {
                            1.0
                        } else {
                            self.touched.shown()
                        })
                        .into(),
                    ),
                ])),
            );
        let actions = parts::across(0.0)
            .grid_column(1)
            .margin(Thickness::new(0.0, 0.0, 8.0, 0.0))
            .opacity(self.touched.shown())
            .children((
                look.more(&group.app, group.muted),
                parts::icon_button(glyphs::CLOSE, &dismiss, look.can_clear)
                    .on_click(look.tell(Message::Dismiss(clear)))
                    .tooltip(dismiss),
            ));
        felt(Border::new().background(CLEAR), ctx)
            .content(
                Grid::new()
                    .height(32.0)
                    .columns([GridLength::STAR, GridLength::Auto])
                    .children((fold, actions)),
            )
            .menu(look.menu(&group.app, group.muted))
    }
}

fn group_cards(group: &Group, grouped: bool, look: &Look) -> View {
    let row = |entry: &Rc<Entry>| {
        component::<Row>(
            entry.item.notification.key.as_str(),
            RowInput {
                entry: entry.clone(),
                icon: group.icon.clone().filter(|_| !grouped),
                muted: group.muted,
                grouped,
                look: look.clone(),
            },
        )
        .keyed()
    };
    let heading = grouped.then(|| {
        component::<Heading>(
            format!("heading {}", group.app),
            HeadingInput {
                group: group.clone(),
                look: look.clone(),
            },
        )
        .keyed()
    });
    let entries = group
        .entries
        .iter()
        .filter(|_| !group.collapsed || !grouped);
    parts::down(4.0)
        .keyed_children(heading.into_iter().chain(entries.map(row)))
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

        let everything = matches.iter().map(|item| {
            let entry = &item.notification;
            (entry.key.clone(), entry.time)
        });
        let everything = everything.collect();
        let refresh = "Refresh notifications";
        let spare = self.sheet_width() - HEADER_WITHOUT_SEARCH;
        let for_app = if self.app_filter.is_some() {
            (spare - SEARCH.0).clamp(0.0, 88.0)
        } else {
            0.0
        };
        let picker_width = ANY_APP_WIDTH + for_app;
        let search_width = (spare - for_app).clamp(SEARCH.0, SEARCH.1);
        let trouble = text::sync_trouble(state).map_or_else(parts::nothing, |(words, warn)| {
            parts::caption(words, if warn { p.warning } else { p.soft })
                .margin(Thickness::new(self.side(), 0.0, self.side(), 8.0))
                .automation_id("sync")
                .automation_live_setting(AutomationLiveSetting::Polite)
                .into()
        });
        let header = self.header(
            "Notifications",
            vec![
                parts::icon_button(glyphs::REFRESH, refresh, text::can_refresh(state))
                    .on_click(ctx.message(Message::Refresh))
                    .tooltip(refresh),
                self.search(
                    ctx,
                    (&self.search, "Search notifications", search_width),
                    &self.search_box,
                    Message::Search,
                ),
                self.app_picker(ctx, picker_width),
                self.view_menu(ctx, layout.group, layout.compact),
                parts::button(
                    Kind::Standard,
                    if filtered {
                        "Clear results"
                    } else {
                        "Clear all"
                    },
                    state.can_clear && !matches.is_empty(),
                )
                .automation_id("clear-all")
                .on_click(ctx.message(Message::Dismiss(everything)))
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
                parts::button(Kind::Standard, "Clear filters", true)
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
            self.scroll(
                parts::down(if layout.compact || !layout.group {
                    4.0
                } else {
                    12.0
                })
                .automation_name("Notifications")
                .automation_id("notifications")
                .keyed_children(groups.iter().map(|group| {
                    let key = if layout.group {
                        format!("app {}", group.app)
                    } else {
                        group.entries[0].item.notification.key.clone()
                    };
                    keyed(key, group_cards(group, layout.group, &look))
                }))
                .into(),
            )
        };
        self.sheet(header, trouble, list)
    }

    fn app_picker(&self, ctx: &ViewContext<Self>, width: f64) -> View {
        let apps = lists::apps(&self.state.notifications, self.app_filter.as_deref());
        let chosen = self
            .app_filter
            .as_ref()
            .and_then(|app| apps.iter().position(|name| name == app))
            .map_or(0, |index| index + 1);
        let names: Vec<String> = std::iter::once(ANY_APP.to_owned())
            .chain(apps.iter().cloned())
            .collect();
        ComboBox::new()
            .min_width(ANY_APP_WIDTH)
            .max_width(width)
            .automation_name("Filter by app")
            .items_source(names)
            .selected_index(chosen)
            .on_selection_changed(ctx.callback(move |index: Option<usize>| {
                Message::AppFilter(
                    index
                        .and_then(|index| index.checked_sub(1))
                        .and_then(|index| apps.get(index).cloned()),
                )
            }))
            .into()
    }

    fn view_menu(&self, ctx: &ViewContext<Self>, group: bool, compact: bool) -> View {
        let ticked = |on: bool, name: &str| {
            if on {
                format!("✓ {name}")
            } else {
                name.to_owned()
            }
        };
        parts::plain_button(Kind::Standard, true)
            .height(32.0)
            .padding(Thickness::xy(12.0, 0.0))
            .automation_id("view")
            .automation_name("View: grouping and compact rows")
            .content(
                parts::across(8.0)
                    .children((parts::words("View"), parts::glyph(glyphs::CHEVRON, 10.0))),
            )
            .menu(Menu::new(
                [
                    MenuItem::item("group", ticked(group, "Group by app")),
                    MenuItem::item("compact", ticked(compact, "Compact rows")),
                ],
                ctx.callback(|key: Key| match key.as_str() {
                    Some("group") => Message::ToggleGroup,
                    _ => Message::ToggleCompact,
                }),
            ))
    }
}
