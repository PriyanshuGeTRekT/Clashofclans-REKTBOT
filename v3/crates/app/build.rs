//! Icon and version of the program for Windows.
fn main() {
    println!("cargo:rerun-if-changed=../../../runtime/assets/crb_icon.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let icon = std::env::var("CRB_APP_DIR").map(|d| format!("{d}/assets/crb_icon.ico")).unwrap_or("../../../runtime/assets/crb_icon.ico".into());
    let mut r = winresource::WindowsResource::new();
    r.set_icon(&icon).set("ProductName", "Clash Rekt Bot").set("FileDescription", "Clash Rekt Bot").set("LegalCopyright", "PriyanshuGeTRekT");
    r.compile().expect("the resources of the program");
}
