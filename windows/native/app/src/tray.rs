use std::{path::PathBuf, rc::Rc};

use tether_native_engine::{self as engine, Event, Players, Release, tray};
use windows_reactor::{
    Application, ApplicationContext, ApplicationView, ApplicationViewContext, Key, Menu, MenuItem,
    NotifyIcon,
};

use crate::{
    Start,
    bridge::{self, Signal},
    sound, video,
    window::{Input, Session, Window},
};

const WINDOW: &str = "main";
const RELEASE: Release = Release {
    version: env!("TETHER_VERSION"),
    key: env!("TETHER_UPDATE_KEY"),
    feed: env!("TETHER_UPDATE_FEED"),
};

pub struct Tray {
    session: Rc<Session>,
    icon: PathBuf,
    contents: tray::Tray,
}

#[derive(Clone)]
pub enum Message {
    Signal(Signal),
    Open,
    Chosen(Key),
}

impl Application for Tray {
    type Input = Start;
    type Message = Message;

    fn create(input: &Start, context: &ApplicationContext<Self>) -> Self {
        let sender = context.sender();
        bridge::listen(move |signal| {
            let _ = sender.send(Message::Signal(signal));
        });
        let app = engine::start(
            input.identity.clone(),
            RELEASE,
            Some(&input.icon),
            Players {
                video: video::player(),
                sound: sound::speaker(),
            },
            bridge::deliver,
        );
        if !input.hidden || bridge::has_files() {
            context.show_window(WINDOW);
        }
        Self {
            contents: tray::contents(&app),
            session: Rc::new(Session::new(app)),
            icon: input.icon.clone(),
        }
    }

    fn update(&mut self, message: Message, context: &ApplicationContext<Self>) {
        match message {
            Message::Signal(Signal::Engine(Event::Tray)) => {
                self.contents = tray::contents(&self.session.app);
            }
            Message::Signal(Signal::Engine(Event::Show)) | Message::Open => {
                context.show_window(WINDOW);
            }
            Message::Signal(Signal::Files) => {
                context.show_window(WINDOW);
                self.session.tell(Signal::Files);
            }
            Message::Signal(Signal::Engine(Event::Quit)) => {
                engine::close(&self.session.app);
                context.exit();
            }
            Message::Signal(Signal::Clipboard) => engine::clipboard_changed(&self.session.app),
            Message::Signal(signal) => self.session.tell(signal),
            Message::Chosen(key) => {
                if let Some(id) = key.as_str() {
                    tray::action(&self.session.app, id);
                }
            }
        }
    }

    fn view(&self, _: &Start, context: &ApplicationViewContext<Self>) -> ApplicationView {
        let items = self.contents.items.iter().map(|item| {
            if item.enabled {
                MenuItem::item(item.id, item.label.as_str())
            } else {
                MenuItem::disabled(item.id, item.label.as_str())
            }
        });
        ApplicationView::new()
            .window::<Window>(WINDOW, Input(self.session.clone()))
            .notify_icon(
                "tray",
                NotifyIcon::new(&self.icon)
                    .tooltip(self.contents.tooltip.as_str())
                    .on_activate(context.callback(|_| Message::Open))
                    .menu(Menu::new(items, context.callback(Message::Chosen))),
            )
    }
}
