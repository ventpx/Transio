//! Easydict's local MDict dictionary support.
mod digest;
pub use digest::ripemd128;

mod inflection;
pub use inflection::inflected_forms;

pub mod catalog;
mod dictionary;
mod html;
mod resources;
pub use dictionary::Dictionary;

pub use resources::companion_paths;

/// Inspect the header and block indexes before saving a selected file.
/// The file-backed reader bounds XML (16 MiB), each index (64 MiB), and
/// the ranges declared in them. Multi-gigabyte resource data stays on disk.
pub fn validate_archive(path: &std::path::Path) -> mdictlib::Result<()> {
    let metadata = path.metadata()?;
    if !metadata.is_file() {
        return Err(mdictlib::Error::InvalidFormat(
            "Not a regular dictionary file",
        ));
    }
    if metadata.len() < 4 {
        return Err(mdictlib::Error::InvalidFormat("File too small"));
    }
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("mdx") => mdictlib::MdxFile::open(path).map(drop),
        Some(ext) if ext.eq_ignore_ascii_case("mdd") => mdictlib::MddFile::open(path).map(drop),
        _ => Err(mdictlib::Error::InvalidFormat(
            "Please import an MDX or MDD file",
        )),
    }
}

#[cfg(feature = "audio")]
mod audio;
#[cfg(feature = "audio")]
pub use audio::decode_pronunciation;
