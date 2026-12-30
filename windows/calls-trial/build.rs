use std::env;

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() || env::var_os("SKIP_RESOURCES").is_some() {
        return;
    }
    winresource::WindowsResource::new()
        .set_manifest_file("app.manifest")
        .set("ProductName", "Tether Calls Trial")
        .set("FileDescription", "Tether Calls Trial")
        .compile()
        .expect("the program's resources should compile");
}
