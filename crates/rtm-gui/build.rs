//! Puts the icon and the version into the Windows program.

fn main() {
    println!("cargo::rerun-if-changed=icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("icon.ico")
            .set("ProductName", "Rust Task Manager")
            .set("FileDescription", "Rust Task Manager");
        if let Err(error) = resource.compile() {
            println!("cargo::warning=The program gets no icon: {error}");
        }
    }
}
