const RELEASES: &str = "https://github.com/aaronburt/tether/releases/download";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    let setting = |name: &str, otherwise: &str| {
        println!("cargo::rerun-if-env-changed={name}");
        let value = std::env::var(name).unwrap_or_else(|_| otherwise.into());
        println!("cargo::rustc-env={name}={value}");
        value
    };
    let version = setting("TETHER_VERSION", "0.0");
    let (name, feed) = match setting("TETHER_EDITION", "beside").as_str() {
        "beside" => ("Tether Native", "native-updates"),
        "replacing" => ("Tether", "desktop-updates"),
        other => panic!("there is no edition {other}"),
    };
    setting("TETHER_UPDATE_KEY", "");
    setting(
        "TETHER_UPDATE_FEED",
        &format!("{RELEASES}/{feed}/latest.json"),
    );
    windows(name, &version);
}

#[cfg(not(windows))]
fn windows(_: &str, _: &str) {}

#[cfg(windows)]
fn windows(name: &str, version: &str) {
    use std::{env, fs, path::Path};

    windows_reactor_setup::as_self_contained();
    winresource::WindowsResource::new()
        .set_icon("icons/icon.ico")
        .set("ProductName", name)
        .set("FileDescription", name)
        .set("ProductVersion", version)
        .set("FileVersion", version)
        .compile()
        .expect("the icon could not be added");

    let out = env::var("OUT_DIR").expect("no output folder");
    let program = Path::new(&out)
        .ancestors()
        .find(|path| path.file_name().is_some_and(|name| name == "build"))
        .and_then(Path::parent)
        .expect("no program folder");
    let licences = Path::new("../../../desktop/app/ui/fonts");
    for (from, to, extension) in [
        (Path::new("fonts"), "fonts", "ttf"),
        (licences, "fonts", "txt"),
        (Path::new("icons"), "icons", "ico"),
        (Path::new("icons"), "icons", "png"),
    ] {
        println!("cargo::rerun-if-changed={}", from.display());
        let folder = program.join(to);
        fs::create_dir_all(&folder).expect("the program folder could not be written");
        for entry in fs::read_dir(from).expect("a folder is missing") {
            let path = entry.expect("a file could not be read").path();
            if path.extension().is_some_and(|found| found == extension) {
                fs::copy(&path, folder.join(path.file_name().expect("no name")))
                    .expect("a file could not be copied");
            }
        }
    }
}
