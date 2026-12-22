fn main() {
    println!("cargo:rerun-if-changed=../assets/haven.ico");
    #[cfg(windows)]
    if let Err(error) = winres::WindowsResource::new()
        .set_icon("../assets/haven.ico")
        .compile()
    {
        panic!("Failed to embed Haven application icon: {error}");
    }
}
