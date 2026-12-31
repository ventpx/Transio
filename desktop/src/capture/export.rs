use super::*;
pub(super) struct Export {
    pub output: Output,
    pub base: Arc<RgbaImage>,
    pub crop: Option<Region>,
    pub source: Option<PathBuf>,
    pub design: document::Design,
    pub wall: Option<Arc<RgbaImage>>,
    pub endpoint: String,
    pub history: bool,
}
impl Export {
    pub(super) async fn run(self) -> Result<Option<Arc<Rendered>>, String> {
        let path = if self.output == Output::Save {
            let Some(file) = rfd::AsyncFileDialog::new()
                .add_filter("PNG", &["png"])
                .set_file_name(format!(
                    "Transio-{}.png",
                    chrono::Local::now().format("%Y%m%d-%H%M%S")
                ))
                .save_file()
                .await
            else {
                return Ok(None);
            };
            let path = if file
                .path()
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
            {
                file.path().to_owned()
            } else {
                let mut name = file.path().as_os_str().to_os_string();
                name.push(".png");
                let path = PathBuf::from(name);
                if path.exists() {
                    return Err("Choose a new PNG filename / 请选择新的 PNG 文件名".into());
                }
                path
            };
            if let Some(source) = self.source
                && path.exists()
                && std::fs::canonicalize(&source).map_err(err)?
                    == std::fs::canonicalize(&path).map_err(err)?
            {
                return Err("Choose a new file / 请选择其他文件以保留原图".into());
            }
            Some(path)
        } else {
            None
        };
        let (img, png, thumbnail) = tokio::task::spawn_blocking(move || {
            let base = match self.crop {
                Some(r) => r.selection(&self.base)?,
                None => self.base,
            };
            let img = if self.design.unchanged(self.wall.is_some()) {
                base
            } else {
                Arc::new(match Arc::try_unwrap(base) {
                    Ok(pixels) => self.design.render_owned(pixels, 1., self.wall.as_deref()),
                    Err(base) => self.design.render(&base, 1., self.wall.as_deref()),
                })
            };
            // Windows and Linux consume raw RGBA for clipboard and pin.
            let png = if self.history
                || cfg!(target_os = "macos")
                || matches!(self.output, Output::Save | Output::Upload)
            {
                Bytes::from(native::encode(&img, image::ImageFormat::Png)?)
            } else {
                Bytes::new()
            };
            if let Some(path) = path {
                let mut file =
                    tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid destination")?)
                        .map_err(err)?;
                std::io::Write::write_all(&mut file, &png).map_err(err)?;
                file.persist(path).map_err(err)?;
            }
            if !self.history {
                return Ok((img, png, None));
            }
            let ratio = (160. / img.width() as f32)
                .min(100. / img.height() as f32)
                .min(1.);
            let small = image::imageops::thumbnail(
                img.as_ref(),
                (img.width() as f32 * ratio).max(1.) as u32,
                (img.height() as f32 * ratio).max(1.) as u32,
            );
            let thumbnail = native::encode(&small, image::ImageFormat::Png)?;
            Ok::<_, String>((img, png, Some(thumbnail)))
        })
        .await
        .map_err(err)??;
        let link = if self.output == Output::Upload {
            let endpoint = https(&self.endpoint)?;
            let mut response = reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(std::time::Duration::from_secs(45))
                .build()
                .map_err(err)?
                .post(endpoint)
                .header("Content-Type", "image/png")
                .body(png.clone())
                .send()
                .await
                .map_err(err)?
                .error_for_status()
                .map_err(err)?;
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(err)? {
                if bytes.len() + chunk.len() > 65536 {
                    return Err("Upload reply too large / 上传响应过大".into());
                }
                bytes.extend_from_slice(&chunk)
            }
            Some(upload_link(std::str::from_utf8(&bytes).map_err(err)?)?)
        } else {
            None
        };
        Ok(Some(Arc::new(Rendered {
            img,
            png,
            thumbnail,
            link,
        })))
    }
}
fn https(value: &str) -> Result<reqwest::Url, String> {
    reqwest::Url::parse(value)
        .ok()
        .filter(|url| url.scheme() == "https" && url.host().is_some())
        .ok_or_else(|| "Expected an HTTPS URL / 需要 HTTPS 链接".into())
}

fn upload_link(body: &str) -> Result<String, String> {
    let json = serde_json::from_str::<serde_json::Value>(body).ok();
    let url = json
        .as_ref()
        .and_then(|j| j.get("url")?.as_str())
        .unwrap_or(body.trim());
    Ok(https(url)?.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn plain_clipboard_export_reuses_pixels_and_only_encodes_needed_formats() {
        let base = Arc::new(RgbaImage::from_pixel(128, 96, image::Rgba([8, 9, 10, 255])));
        for history in [false, true] {
            let result = Export {
                output: Output::Copy,
                base: base.clone(),
                crop: None,
                source: None,
                design: Default::default(),
                wall: None,
                endpoint: String::new(),
                history,
            }
            .run()
            .await
            .unwrap()
            .unwrap();
            assert!(Arc::ptr_eq(&base, &result.img));
            assert_eq!(result.thumbnail.is_some(), history);
            assert_eq!(!result.png.is_empty(), history || cfg!(target_os = "macos"));
        }
    }

    #[test]
    fn accepts_only_https_links() {
        assert!(https("http://example.test").is_err());
        assert!(upload_link(r#"{"url":"file:///example"}"#).is_err());
        assert_eq!(
            upload_link("https://example.test/a.png\n").unwrap(),
            "https://example.test/a.png"
        );
        assert_eq!(
            upload_link(r#"{"url":"https://example.test/b.png"}"#).unwrap(),
            "https://example.test/b.png"
        );
    }
}
