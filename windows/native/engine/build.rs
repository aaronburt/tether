use std::{env, fmt::Write, fs, path::Path};

fn main() {
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("no engine folder"))
        .join("../../../credits/licences");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={}", folder.display());
    let mut files: Vec<_> = fs::read_dir(&folder)
        .expect("the licences are missing")
        .map(|entry| entry.expect("a licence could not be read").path())
        .filter(|path| path.extension().is_some_and(|found| found == "txt"))
        .collect();
    files.sort();
    let mut list = String::from("const LICENCES: &[(&str, &str)] = &[\n");
    for path in files {
        let name = path.file_stem().expect("no name").to_string_lossy();
        let whole = path.display().to_string();
        writeln!(list, "({name:?}, include_str!({whole:?})),").expect("no memory");
    }
    list.push_str("];\n");
    let out = env::var("OUT_DIR").expect("no output folder");
    fs::write(Path::new(&out).join("licences.rs"), list).expect("the licences were not listed");
}
