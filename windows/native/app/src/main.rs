#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod calls;
mod credits;
mod desktop;
mod find;
#[allow(dead_code)]
mod glyphs;
mod inbox;
mod media;
mod pairing;
mod parts;
mod photos;
mod screen;
mod settings;
mod shared;
mod sidebar;
mod sound;
mod theme;
mod tray;
mod video;
mod window;

use std::{path::PathBuf, process::ExitCode};

use tether_native_engine::{Edition, Identity, launch::Launch};
use windows_reactor::App;

use bridge::Opening;

pub struct Start {
    pub identity: Identity,
    pub icon: PathBuf,
    pub hidden: bool,
}

fn main() -> ExitCode {
    let edition = Edition::parse(env!("TETHER_EDITION")).expect("an unknown edition was built");
    let launch = Launch::read(std::env::args_os().skip(1));
    let identity = match Identity::new(edition, launch.profile.as_deref()) {
        Ok(identity) => identity,
        Err(problem) => {
            eprintln!("{problem}");
            return ExitCode::FAILURE;
        }
    };
    let _ = std::env::set_current_dir(std::env::temp_dir());
    match bridge::open(&identity.id, launch.files) {
        Opening::First => {}
        Opening::HandedOver => return ExitCode::SUCCESS,
        Opening::NotTaken => {
            bridge::explain(
                &identity.name,
                "Tether did not take the files. Open Tether, then send them again.",
            );
            return ExitCode::FAILURE;
        }
    }
    let icon = std::env::current_exe()
        .unwrap_or_default()
        .with_file_name("icons")
        .join("icon.ico");
    let start = Start {
        identity,
        icon,
        hidden: launch.hidden,
    };
    match App::run_application::<tray::Tray>(start) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("Tether could not start: {problem}");
            ExitCode::FAILURE
        }
    }
}
