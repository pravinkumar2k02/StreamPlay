fn main() {
    println!("cargo:rerun-if-changed=assets/streamplay.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/streamplay.ico")
            .set("ProductName", "StreamPlay")
            .set("FileDescription", "StreamPlay");
        resource.compile().expect("could not embed the icon and version information");
    }
}
