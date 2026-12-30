fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=TETHER_VERSION");
    let version = std::env::var("TETHER_VERSION").unwrap_or_else(|_| "0.0".into());
    println!("cargo::rustc-env=TETHER_VERSION={version}");
    #[cfg(windows)]
    windows(&version);
}

#[cfg(windows)]
fn windows(version: &str) {
    use std::{env, fs, path::Path};

    windows_reactor_setup::as_self_contained();
    winresource::WindowsResource::new()
        .set_icon("icons/icon.ico")
        .set("ProductName", "Tether Native")
        .set("FileDescription", "Tether Native")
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
