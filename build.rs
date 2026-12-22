fn main() {
    println!("cargo:rerun-if-changed=web/haven.ico");
    #[cfg(windows)]
    if let Err(error) = winres::WindowsResource::new()
        .set_icon("web/haven.ico")
        .compile()
    {
        panic!("Failed to embed Haven application icon: {error}");
    }
}
