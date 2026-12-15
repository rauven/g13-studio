//! Embeds the app icon in the Windows exe (resource id 1, which the tray loads).

fn main() {
    println!("cargo:rerun-if-changed=assets/g13studio.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/g13studio.ico", "1");
        res.set("ProductName", "G13 Studio");
        res.set("FileDescription", "G13 Studio");
        res.compile().expect("embed the app icon");
    }
}
