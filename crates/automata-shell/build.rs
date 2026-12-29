fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "VOLATILE");
        res.set(
            "FileDescription",
            "VOLATILE native Windows 11 taskbar and shell customization",
        );
        res.set("OriginalFilename", "volatile.exe");
        res.set("InternalName", "VOLATILE");
        res.set("LegalCopyright", "Copyright (c) 2026 VOLATILE Contributors");
        res.set_manifest_file("../../resources/volatile.manifest");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource skipped: {err}");
        }
    }
}
