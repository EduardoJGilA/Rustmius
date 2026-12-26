fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=packages/windows/rustmius.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packages/windows/rustmius.ico");
        res.compile().expect("failed to embed Windows icon");
    }
}
