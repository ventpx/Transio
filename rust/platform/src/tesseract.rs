use crate::ocr_geometry::Line;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

fn executable() -> PathBuf {
    #[cfg(target_os = "windows")]
    if let Some(dir) = std::env::var_os("ProgramFiles") {
        let binary = PathBuf::from(dir)
            .join("Tesseract-OCR")
            .join("tesseract.exe");
        if binary.is_file() {
            return binary;
        }
    }
    PathBuf::from("tesseract")
}

fn tess_lang(language: &str) -> Option<&'static str> {
    if matches!(language, "zh-Hant" | "zh-TW" | "zh-HK") {
        return Some("chi_tra");
    }
    Some(match language.split('-').next()? {
        "en" => "eng",
        "zh" => "chi_sim",
        "ja" => "jpn",
        "ko" => "kor",
        "de" => "deu",
        "fr" => "fra",
        "es" => "spa",
        "it" => "ita",
        "pt" => "por",
        "ru" => "rus",
        "uk" => "ukr",
        "ar" => "ara",
        "nl" => "nld",
        "pl" => "pol",
        "tr" => "tur",
        "sv" => "swe",
        "fi" => "fin",
        "da" => "dan",
        "cs" => "ces",
        "he" | "iw" => "heb",
        "hi" => "hin",
        "id" => "ind",
        "vi" => "vie",
        "th" => "tha",
        "ca" => "cat",
        "ro" => "ron",
        "sk" => "slk",
        "hu" => "hun",
        "el" => "ell",
        "lt" => "lit",
        "lv" => "lav",
        "bg" => "bul",
        "ms" => "msa",
        "sl" => "slv",
        "et" => "est",
        "fa" => "fas",
        "te" => "tel",
        "ta" => "tam",
        "ur" => "urd",
        "tl" => "tgl",
        "km" => "khm",
        "lo" => "lao",
        "bn" => "ben",
        "my" => "mya",
        "no" => "nor",
        "sr" => "srp",
        "hr" => "hrv",
        "mn" => "mon",
        "ka" => "kat",
        "ug" => "uig",
        _ => return None,
    })
}
pub(crate) fn recognize(path: &Path, language: &str) -> Result<Vec<Line>, String> {
    let absolute = path.canonicalize().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(executable());
    cmd.arg(absolute).arg("stdout");
    if language != "auto" && !language.is_empty() {
        cmd.args([
            "-l",
            tess_lang(language).ok_or_else(|| format!("Unsupported OCR language: {language}"))?,
        ]);
    } else {
        let langs = Command::new(executable())
            .arg("--list-langs")
            .output()
            .map_err(|e| format!("Install Tesseract OCR and the required language packs: {e}"))?;
        let installed = String::from_utf8_lossy(&langs.stdout);
        let usable: Vec<_> = installed
            .lines()
            .skip(1)
            .filter(|lang| !lang.is_empty() && *lang != "osd" && *lang != "equ")
            .collect();
        if usable.is_empty() {
            return Err("No Tesseract recognition languages are installed.".into());
        }
        cmd.args(["-l", &usable.join("+")]);
    }
    let output = cmd
        .arg("tsv")
        .output()
        .map_err(|e| format!("Install Tesseract OCR and the required language pack: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    let raw = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    super::tsv::parse(&raw)
}
