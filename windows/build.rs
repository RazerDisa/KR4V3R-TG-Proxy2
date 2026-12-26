fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/icon.ico")
            .set("ProductName", "KR4V3R VPN")
            .set("FileDescription", "KR4V3R VPN")
            .set("CompanyName", "KR4V3R");
        res.compile().expect("windows resources");
    }
}
