use super::*;
pub(super) struct Export {
    pub output: Output,
    pub base: Arc<RgbaImage>,
    pub source: Option<PathBuf>,
    pub design: document::Design,
    pub wall: Option<Arc<RgbaImage>>,
    pub endpoint: String,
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
            let img = self.design.render(&self.base, 1., self.wall.as_deref());
            let png = native::encode(&img, image::ImageFormat::Png)?;
            if let Some(path) = path {
                let mut file =
                    tempfile::NamedTempFile::new_in(path.parent().ok_or("Invalid destination")?)
                        .map_err(err)?;
                std::io::Write::write_all(&mut file, &png).map_err(err)?;
                file.persist(path).map_err(err)?;
            }
            let ratio = (160. / img.width() as f32)
                .min(100. / img.height() as f32)
                .min(1.);
            let small = image::imageops::thumbnail(
                &img,
                (img.width() as f32 * ratio).max(1.) as u32,
                (img.height() as f32 * ratio).max(1.) as u32,
            );
            let thumbnail = native::encode(&small, image::ImageFormat::Png)?;
            Ok::<_, String>((img, png, thumbnail))
        })
        .await
        .map_err(err)??;
        let link = if self.output == Output::Upload {
            let endpoint = https(&self.endpoint)?;
            let response = reqwest::Client::builder()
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
            let body = response.text().await.map_err(err)?;
            let json = serde_json::from_str::<serde_json::Value>(&body).ok();
            let url = json
                .as_ref()
                .and_then(|j| j.get("url")?.as_str())
                .unwrap_or(body.trim());
            Some(https(url)?.to_string())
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
