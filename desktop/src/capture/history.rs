use super::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Kind {
    Image,
    Recording,
    Color,
    Text,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    pub id: i64,
    pub kind: Kind,
    pub value: String,
    pub star: bool,
}
impl Entry {
    pub fn matches(&self, filter: Option<Kind>, stars: bool, query: &str) -> bool {
        filter.is_none_or(|k| k == self.kind)
            && (!stars || self.star)
            && self
                .value
                .to_lowercase()
                .contains(&query.trim().to_lowercase())
    }
}
#[derive(Default)]
pub struct Library {
    pub items: Vec<Entry>,
    pub filter: Option<Kind>,
    pub query: String,
    pub stars: bool,
    dir: Option<PathBuf>,
}
impl Library {
    pub fn load(&mut self) -> Result<(), String> {
        if self.dir.is_some() {
            return Ok(());
        }
        let root = crate::settings::project_dirs()
            .ok_or("Missing cache directory")?
            .cache_dir()
            .join("captures");
        self.read(root)
    }
    fn read(&mut self, root: PathBuf) -> Result<(), String> {
        fs::create_dir_all(&root).map_err(err)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).map_err(err)?;
        }
        self.items = match fs::read(root.join("index.json")) {
            Ok(data) => serde_json::from_slice(&data).map_err(err)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(err(e)),
        };
        self.dir = Some(root);
        Ok(())
    }
    pub fn path(&self, id: i64) -> PathBuf {
        self.dir
            .as_ref()
            .expect("library loaded")
            .join(format!("{id}.png"))
    }
    pub fn thumbnail(&self, id: i64) -> PathBuf {
        self.path(id).with_extension("thumb.png")
    }
    pub fn add(
        &mut self,
        kind: Kind,
        value: String,
        png: Option<(&[u8], &[u8])>,
        limit: usize,
    ) -> Result<(), String> {
        if limit == 0 {
            return Ok(());
        }
        self.load()?;
        let id = chrono::Utc::now()
            .timestamp_micros()
            .max(self.items.first().map_or(0, |i| i.id.saturating_add(1)));
        if let Some((bytes, thumb)) = png {
            let mut file =
                tempfile::NamedTempFile::new_in(self.dir.as_ref().unwrap()).map_err(err)?;
            std::io::Write::write_all(&mut file, bytes).map_err(err)?;
            file.persist_noclobber(self.path(id)).map_err(err)?;
            if let Err(e) = fs::write(self.thumbnail(id), thumb) {
                let _ = fs::remove_file(self.path(id));
                return Err(err(e));
            }
        }
        let mut items = self.items.clone();
        items.insert(
            0,
            Entry {
                id,
                kind,
                value,
                star: false,
            },
        );
        let result = self.commit(items, limit);
        if result.is_err() && png.is_some() {
            let _ = fs::remove_file(self.path(id));
            let _ = fs::remove_file(self.thumbnail(id));
        }
        result
    }
    pub fn commit(&mut self, mut items: Vec<Entry>, limit: usize) -> Result<(), String> {
        self.load()?;
        let mut count = 0;
        items.retain(|i| {
            if i.star {
                return true;
            }
            count += 1;
            count <= limit
        });
        let dir = self.dir.as_ref().unwrap();
        let file = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
        serde_json::to_writer(&file, &items).map_err(err)?;
        file.persist(dir.join("index.json")).map_err(err)?;
        // Only remove cache files whose names we generate. External videos
        // are references, never delete their source files.
        for old in &self.items {
            if old.kind == Kind::Image && !items.iter().any(|i| i.id == old.id) {
                let _ = fs::remove_file(self.path(old.id));
                let _ = fs::remove_file(self.thumbnail(old.id));
            }
        }
        self.items = items;
        Ok(())
    }
}
pub fn copy_file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("File not found / 找不到文件".into());
    }
    clipboard(|c| c.set().file_list(&[path]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eviction_and_reload() {
        let tmp = tempfile::tempdir().unwrap();
        let mut lib = Library::default();
        lib.read(tmp.path().into()).unwrap();
        lib.add(Kind::Image, "first".into(), Some((b"abc", b"thumb")), 1)
            .unwrap();
        let first = lib.path(lib.items[0].id);
        lib.items[0].star = true;
        lib.add(Kind::Image, "second".into(), Some((b"abc", b"thumb")), 1)
            .unwrap();
        let second = lib.path(lib.items[0].id);
        lib.add(Kind::Color, "#AA33CC".into(), None, 1).unwrap();
        lib.read(tmp.path().into()).unwrap();
        assert!(first.exists() && !second.exists());
        assert_eq!(lib.items.len(), 2);
        assert!(lib.items[0].matches(Some(Kind::Color), false, "aa33"));
        assert!(lib.items[1].matches(None, true, "FIRST"));
    }
}
