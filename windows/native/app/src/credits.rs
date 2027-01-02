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
        let heading = Grid::new()
            .columns([GridLength::STAR, GridLength::Auto])
            .column_spacing(16.0)
            .children((
                parts::down(0.0)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((
                        parts::strong(name, p.ink),
                        parts::note(&credit.purpose, p.soft),
                        parts::note(format!("{} · {}", credit.by, credit.licence), p.soft),
                    )),
                parts::across(8.0)
                    .grid_column(1)
                    .vertical_alignment(VerticalAlignment::Center)
                    .children((
                        parts::button(
                            p,
                            Kind::Quiet,
                            if reading { "Hide licence" } else { "Licence" },
                            true,
                        )
                        .automation_name(if reading {
                            format!("Hide the licence of {name}")
                        } else {
                            format!("Licence of {name}")
                        })
                        .on_click(ctx.message(Message::Credits(Crediting::Licence(name.clone())))),
                        parts::icon_button(
                            p,
                            glyphs::OPEN,
                            36.0,
                            &format!("Open the page of {name}"),
                            true,
                        )
                        .on_click(ctx.message(Message::Credits(Crediting::Project(credit.clone()))))
                        .tooltip(&credit.link),
                    )),
            ));
        parts::card(p)
            .padding(Thickness::xy(16.0, 14.0))
            .content(parts::down(12.0).children(parts::shown([
                Some(heading.into()),
                reading.then(|| {
                    Border::new()
                        .border_brush(p.line)
                        .border_thickness(Thickness::new(0.0, 1.0, 0.0, 0.0))
                        .padding(Thickness::new(0.0, 12.0, 0.0, 0.0))
                        .content(
                            parts::mono(credit.terms(), p.soft)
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
        let p = &self.p;
        let mut parts = vec![
            parts::text(
                "Tether uses code, fonts and icons from these projects. Thank you to everyone who makes them.",
                p.soft,
            )
            .into(),
        ];
        parts.extend(credits.groups.iter().map(|group| {
            self.group(
                &group.name,
                group
                    .credits
                    .iter()
                    .map(|credit| {
                        let reading = credits.licence.as_ref() == Some(&credit.name);
                        self.credit_card(ctx, credit, reading)
                    })
                    .collect(),
            )
        }));
        let back = parts::button(p, Kind::Quiet, "Back", true)
            .automation_id("credits-back")
            .on_click(ctx.message(Message::Credits(Crediting::Close)))
            .into();
        let page = parts::down(24.0).automation_id("credits").children(parts);
        Grid::new()
            .rows([GridLength::Auto, GridLength::STAR])
            .children((
                self.header_after(Some(back), glyphs::INFO, "Credits", Vec::new()),
                Border::new()
                    .grid_row(1)
                    .content(self.settings_sheet(page.into())),
            ))
            .into()
    }
}
