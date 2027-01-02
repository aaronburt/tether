use tether_native_engine::credits::{self as list, Credit, Group};
use windows_reactor::*;

use crate::{
    glyphs,
    parts::{self, Kind},
    window::{Message, Window},
};

#[derive(Clone, Debug, PartialEq)]
pub enum Crediting {
    Open,
    Close,
    Licence(String),
    Project(Credit),
}

pub struct Credits {
    groups: Vec<Group>,
    licence: Option<String>,
}

impl Window {
    pub fn credit(&mut self, act: Crediting, context: &ComponentContext<Self>) {
        match act {
            Crediting::Open => {
                self.credits = Some(Credits {
                    groups: list::credits(),
                    licence: None,
                });
            }
            Crediting::Close => self.credits = None,
            Crediting::Licence(name) => {
                if let Some(credits) = &mut self.credits {
                    credits.licence = (credits.licence.as_ref() != Some(&name)).then_some(name);
                }
            }
            Crediting::Project(credit) => {
                let opened = credit.open();
                self.run(opened);
            }
        }
        self.tick(context);
    }

    fn credit_card(&self, ctx: &ViewContext<Self>, credit: &Credit, reading: bool) -> View {
        let p = &self.p;
        let name = &credit.name;
        let words = parts::down(0.0)
            .vertical_alignment(VerticalAlignment::Center)
            .children((
                parts::text(name, p.ink),
                parts::caption(&credit.purpose, p.soft).text_wrapping(TextWrapping::Wrap),
                parts::caption(format!("{} · {}", credit.by, credit.licence), p.soft)
                    .text_wrapping(TextWrapping::Wrap),
            ));
        let licence = parts::button(
            Kind::Standard,
            if reading { "Hide licence" } else { "Licence" },
            true,
        )
        .automation_name(if reading {
            format!("Hide the licence of {name}")
        } else {
            format!("Licence of {name}")
        })
        .on_click(ctx.message(Message::Credits(Crediting::Licence(name.clone()))));
        let page = parts::icon_button(glyphs::EXTERNAL, &format!("Open the page of {name}"), true)
            .on_click(ctx.message(Message::Credits(Crediting::Project(credit.clone()))))
            .tooltip(&credit.link);
        let heading = Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .column_spacing(16.0)
            .children((
                words,
                parts::across(8.0)
                    .grid_column(1)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((licence, page)),
            ));
        parts::card(p)
            .padding(Thickness::xy(16.0, 12.0))
            .content(parts::down(12.0).children(parts::shown([
                Some(heading.into()),
                reading.then(|| {
                    Border::new()
                        .border_brush(p.divider)
                        .border_thickness(Thickness::new(0.0, 1.0, 0.0, 0.0))
                        .padding(Thickness::new(0.0, 12.0, 0.0, 0.0))
                        .content(
                            parts::caption(credit.terms(), p.soft)
                                .text_wrapping(TextWrapping::Wrap)
                                .is_text_selection_enabled(true)
                                .automation_id("licence"),
                        )
                        .into()
                }),
            ])))
            .into()
    }

    pub fn credits(&self, ctx: &ViewContext<Self>, credits: &Credits) -> View {
        let thanks = parts::text(
            "Tether uses code from these projects. Thank you to everyone who makes them.",
            self.p.soft,
        )
        .text_wrapping(TextWrapping::Wrap)
        .into();
        let groups = credits.groups.iter().map(|group| {
            let cards = group
                .credits
                .iter()
                .map(|credit| {
                    let reading = credits.licence.as_ref() == Some(&credit.name);
                    self.credit_card(ctx, credit, reading)
                })
                .collect();
            self.group(&group.name, cards)
        });
        let page = parts::down(24.0)
            .automation_id("credits")
            .children(std::iter::once(thanks).chain(groups).collect::<Vec<View>>());
        let back = parts::icon_button(glyphs::ARROW_BACK, "Back to settings", true)
            .automation_id("credits-back")
            .on_click(ctx.message(Message::Credits(Crediting::Close)))
            .into();
        self.settings_sheet(
            self.header_after(Some(back), "Credits", Vec::new()),
            page.into(),
        )
    }
}
