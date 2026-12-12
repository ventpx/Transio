use embedinator::{Icon, ResourceBuilder};

fn main() {
    println!("cargo:rerun-if-changed=assets/Transio-256.png");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Emit COFF directly so cross builds also carry the Explorer icon.
        let png = std::fs::read("assets/Transio-256.png").expect("Transio app icon");
        ResourceBuilder::from_env()
            .add_string("ProductName", "Transio")
            .add_string("FileDescription", "Transio")
            .add_string("OriginalFilename", "Transio.exe")
            .add_icon(1, Icon::from_png_bytes(png))
            .finish();
    }
}
