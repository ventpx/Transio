//! File selection must preserve the source application's error categories.
use easydict_mdict::catalog::{ImportError, resolve_headword};
use std::fs;
use std::path::PathBuf;

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn malformed_and_protected_archives_report_distinct_errors() {
    let name = format!("easydict-mdict-import-{}", std::process::id());
    let path = std::env::temp_dir().join(name);
    fs::create_dir(&path).unwrap();
    let dir = Fixture(path);
    let orphan = dir.0.join("orphan.mdd");
    fs::write(&orphan, []).unwrap();
    assert!(matches!(
        resolve_headword(orphan, &[]),
        Err(ImportError::InvalidFormat(
            "Please import the matching MDX file first"
        ))
    ));
    let file = dir.0.join("empty.mdx");
    assert!(matches!(
        resolve_headword(file.clone(), &[]),
        Err(ImportError::Io(_))
    ));
    fs::write(&file, []).unwrap();
    assert!(matches!(
        resolve_headword(file, &[]),
        Err(ImportError::InvalidFormat("File too small"))
    ));

    // Bit zero requires a password, unlike our supported encrypted keyword index.
    let mut mdx = include_bytes!("../verification/encrypted.mdx").to_vec();
    let size = u32::from_be_bytes(mdx[..4].try_into().unwrap()) as usize;
    let xml = &mut mdx[4..4 + size];
    let marker: Vec<u8> = "Encrypted=\"2"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let offset = xml.windows(marker.len()).position(|s| s == marker).unwrap();
    xml[offset + marker.len() - 2] = b'3';
    let (mut a, mut b) = (1u32, 0u32);
    for byte in xml {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    mdx[4 + size..8 + size].copy_from_slice(&((b << 16) | a).to_le_bytes());
    let protected = dir.0.join("protected.mdx");
    fs::write(&protected, mdx).unwrap();
    assert!(matches!(
        resolve_headword(protected, &[]),
        Err(ImportError::MissingPasscode)
    ));
}
