use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{now, write_atomic};

/// Câte fișiere ține minte lista.
const MAX: usize = 12;

/// Un fișier deschis sau salvat de curând.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecentFile {
    pub path: String,
    /// Ultima deschidere sau salvare [secunde de la 1970]
    pub used: u64,
    /// Fișierul nu mai e la locul lui (mutat, șters, stick scos)
    #[serde(default, skip_deserializing)]
    pub missing: bool,
}

/// Lista fișierelor recente, ținută într-un fișier JSON din dosarul aplicației.
#[derive(Debug, Clone)]
pub struct Recent {
    file: PathBuf,
}

impl Recent {
    pub fn new(file: impl Into<PathBuf>) -> Self {
        Self { file: file.into() }
    }

    fn stored(&self) -> Vec<RecentFile> {
        fs::read(&self.file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Fișierele recente, cel mai nou primul; cele dispărute rămân în listă, marcate.
    pub fn list(&self) -> Vec<RecentFile> {
        let mut list = self.stored();
        for f in &mut list {
            f.missing = !Path::new(&f.path).is_file();
        }
        list
    }

    /// `path` e în listă? (doar fișierele din listă se pot deschide fără dialog)
    pub fn knows(&self, path: &Path) -> bool {
        self.stored().iter().any(|f| Path::new(&f.path) == path)
    }

    /// Trece `path` pe primul loc al listei.
    pub fn remember(&self, path: &Path) -> std::io::Result<()> {
        let mut list = self.stored();
        list.retain(|f| Path::new(&f.path) != path);
        list.insert(
            0,
            RecentFile {
                path: path.to_string_lossy().into_owned(),
                used: now(),
                missing: false,
            },
        );
        list.truncate(MAX);
        self.store(&list)
    }

    /// Scoate `path` din listă.
    pub fn forget(&self, path: &Path) -> std::io::Result<()> {
        let mut list = self.stored();
        list.retain(|f| Path::new(&f.path) != path);
        self.store(&list)
    }

    fn store(&self, list: &[RecentFile]) -> std::io::Result<()> {
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir)?;
        }
        let json = serde_json::to_vec_pretty(list).map_err(std::io::Error::other)?;
        write_atomic(&self.file, &json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_without_duplicates() {
        let dir = crate::tests::temp_dir("recent");
        let recent = Recent::new(dir.join("date").join("recente.json"));
        assert!(recent.list().is_empty());
        let (a, b) = (dir.join("a.json"), dir.join("b.json"));
        fs::write(&a, "{}").unwrap();
        recent.remember(&a).unwrap();
        recent.remember(&b).unwrap();
        recent.remember(&a).unwrap();
        let list = recent.list();
        assert_eq!(list.len(), 2);
        assert_eq!(Path::new(&list[0].path), a);
        assert!(!list[0].missing);
        assert!(list[1].missing, "b.json nu există pe disc");
        assert!(recent.knows(&b));
        recent.forget(&b).unwrap();
        assert!(!recent.knows(&b));
    }

    #[test]
    fn keeps_a_bounded_list_and_survives_a_broken_file() {
        let dir = crate::tests::temp_dir("recent-max");
        let recent = Recent::new(dir.join("recente.json"));
        for i in 0..MAX + 5 {
            recent.remember(&dir.join(format!("{i}.json"))).unwrap();
        }
        assert_eq!(recent.list().len(), MAX);
        fs::write(dir.join("recente.json"), "nu e json").unwrap();
        assert!(recent.list().is_empty());
        recent.remember(&dir.join("x.json")).unwrap();
        assert_eq!(recent.list().len(), 1);
    }
}
