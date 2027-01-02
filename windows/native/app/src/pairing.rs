use tether_native_engine::{self as engine, Qr, ui::text};
use windows_reactor::*;

use crate::{
    parts::{self, Kind},
    settings::{Setting, Switching},
    theme::WHITE,
    window::{Message, Window},
};

const QUIET_MODULES: usize = 4;

fn squares(qr: &Qr) -> String {
    let dark = |x: usize, y: usize| qr.dark[y * qr.width + x];
    let mut path = String::new();
    for y in 0..qr.width {
        let mut x = 0;
        while x < qr.width {
            let start = x;
            while x < qr.width && dark(x, y) {
                x += 1;
            }
            if x > start {
                let (left, top) = (start + QUIET_MODULES, y + QUIET_MODULES);
                path += &format!("M{left} {top}h{}v1h-{}z", x - start, x - start);
            }
            x += 1;
        }
    }
    path
}

fn drawing(qr: &Qr) -> EncodedImage {
    let side = qr.width + 2 * QUIET_MODULES;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{0}" height="{0}" viewBox="0 0 {side} {side}" shape-rendering="crispEdges"><path fill="#ffffff" d="M0 0h{side}v{side}h-{side}z"/><path fill="#000000" d="{1}"/></svg>"##,
        side * 16,
        squares(qr)
    );
    EncodedImage::new(svg.into_bytes())
}

impl Window {
    pub fn setup(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let switching = self.switching == Switching::Working;
        let busy = self.connecting || switching;
        let ready = !busy && !self.setup_key.trim().is_empty();
        let label = "Setup key from your relay's page";
        let form = parts::down(8.0).children((
            parts::text(label, p.ink),
            TextBox::new()
                .text(&self.setup_key)
                .placeholder_text("Paste it here")
                .accepts_return(true)
                .text_wrapping(TextWrapping::Wrap)
                .is_enabled(!busy)
                .height(88.0)
                .automation_id("setup-key")
                .automation_name(label)
                .on_text_changed(
                    ctx.callback(|text: std::rc::Rc<str>| Message::SetupKey(text.to_string())),
                ),
        ));
        let page = parts::down(20.0)
            .width(400.0)
            .margin(Thickness::new(24.0, 0.0, 24.0, 48.0))
            .horizontal_alignment(HorizontalAlignment::Center)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                parts::down(4.0).children((
                    parts::title("Connect to your relay", p.ink)
                        .automation_heading_level(AutomationHeadingLevel::Level1),
                    parts::text(
                        "Your phone's notifications travel through it, encrypted.",
                        p.soft,
                    ),
                )),
                form,
                parts::button(
                    Kind::Accent,
                    if self.connecting {
                        "Connecting"
                    } else {
                        "Continue"
                    },
                    ready,
                )
                .min_width(120.0)
                .horizontal_alignment(HorizontalAlignment::Right)
                .automation_id("setup-submit")
                .on_click(ctx.message(Message::SetUp)),
                parts::button(
                    Kind::Subtle,
                    if switching {
                        "Opening a port on this PC"
                    } else {
                        "Connect without a relay (testing)"
                    },
                    !busy,
                )
                .automation_id("setup-direct")
                .on_click(ctx.message(Message::Setting(Setting::AskDirect))),
            ));
        ScrollViewer::new().content(page).into()
    }

    fn code(&self, qr: &Qr) -> View {
        let side = (self.size.1 * 0.44).min(256.0);
        parts::card(&self.p)
            .background(WHITE)
            .corner_radius(8.0)
            .padding(16.0)
            .vertical_alignment(VerticalAlignment::Center)
            .content(
                Image::new()
                    .source_svg(self.drawn(qr))
                    .stretch(Stretch::Uniform)
                    .width(side)
                    .height(side)
                    .automation_id("qr")
                    .automation_name("Pairing code"),
            )
            .into()
    }

    fn reach_words(&self) -> Option<View> {
        let direct = self.state.direct.as_ref()?;
        let p = &self.p;
        let (heading, reason, warn) = text::reach(direct);
        let words = parts::down(4.0)
            .margin(Thickness::new(0.0, 8.0, 0.0, 0.0))
            .children((
                parts::strong(heading, if warn { p.warning } else { p.ink })
                    .automation_id("reach")
                    .automation_live_setting(AutomationLiveSetting::Polite),
                parts::text(reason, p.soft),
            ));
        Some(words.into())
    }

    pub fn pairing(&self, ctx: &ViewContext<Self>) -> View {
        let p = &self.p;
        let direct = self.state.direct.is_some();
        let waits = !direct && !matches!(self.state.link, "waiting" | "secured");
        let code = self.state.qr.as_ref().map(|qr| self.code(qr));
        let scan = if direct {
            "Scan this with the newest Tether on your phone, while both are on the same network."
        } else {
            "Scan this with Tether on your phone."
        };
        let words = parts::down(8.0)
            .grid_column(1)
            .vertical_alignment(VerticalAlignment::Center)
            .children(parts::shown([
                Some(
                    parts::title("Pair your phone", p.ink)
                        .automation_heading_level(AutomationHeadingLevel::Level1)
                        .into(),
                ),
                code.is_some().then(|| parts::text(scan, p.ink).into()),
                code.is_some().then(|| {
                    parts::text(
                        "It links this one phone to this PC. Don't share a picture of it.",
                        p.soft,
                    )
                    .into()
                }),
                waits.then(|| {
                    parts::text(
                        "The code starts working once this PC reaches your relay.",
                        p.warning,
                    )
                    .into()
                }),
                self.reach_words(),
                direct.then(|| {
                    parts::button(
                        Kind::Standard,
                        "Stop testing",
                        self.switching != Switching::Working,
                    )
                    .automation_id("direct-stop")
                    .margin(Thickness::new(0.0, 8.0, 0.0, 0.0))
                    .on_click(ctx.message(Message::Setting(Setting::Direct(false))))
                    .into()
                }),
            ]));
        ScrollViewer::new()
            .content(
                Grid::new()
                    .max_width(720.0)
                    .margin(24.0)
                    .columns([GridLength::Auto, GridLength::STAR])
                    .column_spacing(40.0)
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((code.unwrap_or_else(parts::nothing), words)),
            )
            .into()
    }

    fn drawn(&self, qr: &Qr) -> EncodedImage {
        let mut drawn = self.drawn_code.borrow_mut();
        match &*drawn {
            Some((known, picture)) if known == qr => picture.clone(),
            _ => {
                let picture = drawing(qr);
                *drawn = Some((qr.clone(), picture.clone()));
                picture
            }
        }
    }

    pub fn connect(&mut self, context: &ComponentContext<Self>) {
        if self.connecting {
            return;
        }
        self.connecting = true;
        self.run::<()>(Ok(()));
        let done = context.completion();
        let work = engine::set_up(self.app(), self.setup_key.clone());
        engine::spawn(async move {
            let _ = done.complete(Message::SetUpDone(engine::settled(work).await));
        });
    }
}
