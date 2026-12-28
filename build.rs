fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set("ProductName", "Grinkeeper");
        resource.set("FileDescription", "Grinkeeper");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=cannot embed the icon: {error}");
        }
    }
}
