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

use tether_native_engine::{Edition, Identity};
use windows_reactor::App;

pub struct Start {
    pub identity: Identity,
    pub icon: PathBuf,
    pub hidden: bool,
}

fn profile() -> Option<String> {
    let mut words = std::env::args().skip(1);
    words.find(|word| word == "--profile")?;
    Some(words.next().unwrap_or_default())
}

fn main() -> ExitCode {
    let edition = Edition::parse(env!("TETHER_EDITION")).expect("an unknown edition was built");
    let identity = match Identity::new(edition, profile().as_deref()) {
        Ok(identity) => identity,
        Err(problem) => {
            eprintln!("{problem}");
            return ExitCode::FAILURE;
        }
    };
    let _ = std::env::set_current_dir(std::env::temp_dir());
    if !bridge::open(&identity.id) {
        return ExitCode::SUCCESS;
    }
    let icon = std::env::current_exe()
        .unwrap_or_default()
        .with_file_name("icons")
        .join("icon.ico");
    let start = Start {
        identity,
        icon,
        hidden: std::env::args().any(|word| word == "--minimized"),
    };
    match App::run_application::<tray::Tray>(start) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("Tether could not start: {problem}");
            ExitCode::FAILURE
        }
    }
}
