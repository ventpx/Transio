use embedinator::{Icon, ResourceBuilder};

fn main() {
    println!("cargo:rerun-if-env-changed=TRANSIO_VERSION");
    let version =
        std::env::var("TRANSIO_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());
    let parsed = semver::Version::parse(&version).expect("invalid Transio version");
    println!("cargo:rustc-env=TRANSIO_VERSION={version}");
    println!("cargo:rerun-if-changed=../desktop/assets/Transio-256.png");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Emit COFF directly so cross builds also carry the Explorer icon.
        let png = std::fs::read("../desktop/assets/Transio-256.png").expect("Transio app icon");
        let component = |n| u16::try_from(n).expect("version exceeds Windows resource limits");
        let numeric = embedinator::Version::new(
            component(parsed.major),
            component(parsed.minor),
            component(parsed.patch),
            0,
        );
        let server = env!("CARGO_PKG_NAME") == "transio-server";
        let author = env!("CARGO_PKG_AUTHORS");
        ResourceBuilder::from_env()
            .set_file_version(numeric)
            .set_product_version(numeric)
            .add_string("FileVersion", version.clone())
            .add_string("ProductVersion", version)
            .add_string("ProductName", "Transio")
            .add_string("CompanyName", author)
            .add_string("LegalCopyright", format!("© {author}"))
            .add_string(
                "FileDescription",
                if server {
                    "Transio HTTP Server"
                } else {
                    "Transio"
                },
            )
            .add_string(
                "OriginalFilename",
                if server {
                    "transio-server.exe"
                } else {
                    "Transio.exe"
                },
            )
            .add_icon(1, Icon::from_png_bytes(png))
            .finish();
    }
}
