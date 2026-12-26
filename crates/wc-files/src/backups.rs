use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::{now, write_atomic};

/// Câte copii se păstrează din fiecare fel (cele mai noi).
const KEEP: usize = 25;
const EXT: &str = ".woodcalc.json";

/// Ce fel de copie e.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupKind {
    /// Proiectul în lucru, cu modificări care nu sunt în niciun fișier salvat
    Unsaved,
    /// Proiectul în lucru, la fel cu fișierul lui salvat
    Saved,
    /// Fișierul de pe disc, așa cum era înainte să fie salvat peste el
    Previous,
}

impl BackupKind {
    const ALL: [Self; 3] = [Self::Unsaved, Self::Saved, Self::Previous];

    /// Cuvântul din numele fișierului.
    fn word(self) -> &'static str {
        match self {
            Self::Unsaved => "lucru",
            Self::Saved => "salvat",
            Self::Previous => "inainte",
        }
    }

    /// Copiile proiectului în lucru împart aceeași limită; cele dinaintea salvării au limita lor.
    fn is_session(self) -> bool {
        self != Self::Previous
    }
}

/// O copie de siguranță din dosar.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BackupInfo {
    /// Numele fișierului din dosarul copiilor
    pub id: String,
    /// Numele proiectului (la copiile dinaintea salvării: al fișierului)
    pub name: String,
    pub kind: BackupKind,
    /// Când a fost scrisă [secunde de la 1970]
    pub saved: u64,
    /// Mărimea [octeți]
    pub size: u64,
}

/// Dosarul cu copii de siguranță. Fiecare copie e un proiect întreg, care se poate deschide și
/// direct din Explorer; numele fișierului spune ce e: `<număr>-<fel>-<nume proiect>.woodcalc.json`.
#[derive(Debug, Clone)]
pub struct Backups {
    dir: PathBuf,
}

impl Backups {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Scrie proiectul în lucru. O sesiune de lucru (de la „proiect nou” sau de la deschidere până
    /// la următoarea) are o singură copie, rescrisă la fiecare apel; `session` e numărul ei.
    /// `saved` = proiectul e la fel cu fișierul lui de pe disc.
    pub fn write_session(
        &self,
        session: u64,
        name: &str,
        contents: &str,
        saved: bool,
    ) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let kind = if saved {
            BackupKind::Saved
        } else {
            BackupKind::Unsaved
        };
        let id = file_name(session, kind, name);
        write_atomic(&self.dir.join(&id), contents.as_bytes())?;
        // aceeași sesiune sub alt nume de proiect sau în altă stare: rămâne doar cea de acum
        for old in self.list() {
            if old.id != id && old.kind.is_session() && number_of(&old.id) == Some(session) {
                let _ = fs::remove_file(self.dir.join(&old.id));
            }
        }
        self.prune();
        Ok(())
    }

    /// Înainte de a salva peste `path`: păstrează o copie a fișierului de acum. Fără fișier, nu
    /// face nimic.
    pub fn keep_previous(&self, path: &Path) -> io::Result<()> {
        if !path.is_file() {
            return Ok(());
        }
        fs::create_dir_all(&self.dir)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name = name.strip_suffix(EXT).unwrap_or(&name);
        // două salvări în aceeași secundă: numărul următor liber
        let mut number = now();
        while self.list().iter().any(|b| number_of(&b.id) == Some(number)) {
            number += 1;
        }
        fs::copy(
            path,
            self.dir.join(file_name(number, BackupKind::Previous, name)),
        )?;
        self.prune();
        Ok(())
    }

    /// Copiile din dosar, cea mai nouă prima.
    pub fn list(&self) -> Vec<BackupInfo> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut list: Vec<BackupInfo> = entries
            .flatten()
            .filter_map(|e| {
                let id = e.file_name().to_string_lossy().into_owned();
                let (kind, name) = parse(&id)?;
                let meta = e.metadata().ok()?;
                let saved = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs());
                Some(BackupInfo {
                    id,
                    name,
                    kind,
                    saved,
                    size: meta.len(),
                })
            })
            .collect();
        // la aceeași secundă, numărul din nume (crescător în timp) decide
        list.sort_by(|a, b| {
            (b.saved, number_of(&b.id))
                .cmp(&(a.saved, number_of(&a.id)))
                .then_with(|| a.id.cmp(&b.id))
        });
        list
    }

    /// Conținutul copiei `id` (un nume din [`Backups::list`], nu o cale).
    pub fn read(&self, id: &str) -> io::Result<String> {
        if parse(id).is_none() || id.contains(['/', '\\']) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "nu este o copie de siguranță",
            ));
        }
        fs::read_to_string(self.dir.join(id))
    }

    /// Șterge copiile vechi, peste [`KEEP`] din fiecare fel.
    fn prune(&self) {
        let list = self.list();
        for session in [true, false] {
            for old in list
                .iter()
                .filter(|b| b.kind.is_session() == session)
                .skip(KEEP)
            {
                let _ = fs::remove_file(self.dir.join(&old.id));
            }
        }
    }
}

fn file_name(number: u64, kind: BackupKind, name: &str) -> String {
    format!("{number}-{}-{}{EXT}", kind.word(), safe_name(name))
}

/// Numele proiectului ca parte dintr-un nume de fișier valabil și pe Windows.
fn safe_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(60)
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    if clean.is_empty() {
        "proiect".into()
    } else {
        clean.into()
    }
}

/// Numărul de la începutul numelui: sesiunea sau secunda copiei.
fn number_of(id: &str) -> Option<u64> {
    id.split('-').next()?.parse().ok()
}

/// Felul și numele proiectului din numele fișierului; `None` dacă nu e o copie făcută de aplicație.
fn parse(id: &str) -> Option<(BackupKind, String)> {
    let rest = id.strip_suffix(EXT)?;
    let (number, rest) = rest.split_once('-')?;
    number.parse::<u64>().ok()?;
    let (word, name) = rest.split_once('-')?;
    let kind = BackupKind::ALL.into_iter().find(|k| k.word() == word)?;
    Some((kind, name.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_copy_per_session_follows_name_and_state() {
        let b = Backups::new(crate::tests::temp_dir("backups").join("copii"));
        assert!(b.list().is_empty());
        b.write_session(100, "Casa A", "v1", false).unwrap();
        b.write_session(100, "Casa A", "v2", false).unwrap();
        b.write_session(200, "Garaj: nou?", "g", false).unwrap();
        b.write_session(100, "Casa B", "v3", true).unwrap();
        let list = b.list();
        assert_eq!(list.len(), 2);
        let a = list.iter().find(|x| x.id.starts_with("100-")).unwrap();
        assert_eq!((a.name.as_str(), a.kind), ("Casa B", BackupKind::Saved));
        assert_eq!(b.read(&a.id).unwrap(), "v3");
        let g = list.iter().find(|x| x.id.starts_with("200-")).unwrap();
        assert_eq!(g.name, "Garaj_ nou_");
        assert_eq!(g.kind, BackupKind::Unsaved);
    }

    #[test]
    fn previous_version_is_kept_before_overwrite() {
        let dir = crate::tests::temp_dir("backups-prev");
        let b = Backups::new(dir.join("copii"));
        let file = dir.join("Casa.woodcalc.json");
        b.keep_previous(&file).unwrap();
        assert!(
            b.list().is_empty(),
            "fără fișier vechi nu e nimic de păstrat"
        );
        fs::write(&file, "vechi").unwrap();
        b.keep_previous(&file).unwrap();
        fs::write(&file, "mai nou").unwrap();
        b.keep_previous(&file).unwrap();
        let list = b.list();
        assert_eq!(list.len(), 2);
        assert!(list
            .iter()
            .all(|x| x.kind == BackupKind::Previous && x.name == "Casa"));
        assert_eq!(b.read(&list[0].id).unwrap(), "mai nou");
        assert_eq!(b.read(&list[1].id).unwrap(), "vechi");
    }

    #[test]
    fn old_copies_are_pruned_and_foreign_files_ignored() {
        let b = Backups::new(crate::tests::temp_dir("backups-prune"));
        fs::write(b.dir().join("note.txt"), "ale utilizatorului").unwrap();
        fs::write(b.dir().join("abc-lucru-x.woodcalc.json"), "{}").unwrap();
        for s in 0..KEEP as u64 + 4 {
            b.write_session(1000 + s, "P", "{}", false).unwrap();
        }
        let list = b.list();
        assert_eq!(list.len(), KEEP);
        assert!(list.iter().all(|x| number_of(&x.id).unwrap() >= 1004));
        assert!(b.dir().join("note.txt").exists());
        assert!(b.read("note.txt").is_err());
        assert!(b.read("../1-lucru-x.woodcalc.json").is_err());
    }

    #[test]
    fn names_are_safe_file_names() {
        assert_eq!(safe_name("  "), "proiect");
        assert_eq!(safe_name("a/b\\c."), "a_b_c");
        assert_eq!(safe_name(&"x".repeat(200)).len(), 60);
        assert_eq!(
            parse("12-lucru-Casa - etaj.woodcalc.json"),
            Some((BackupKind::Unsaved, "Casa - etaj".into()))
        );
        assert_eq!(parse("12-altceva-x.woodcalc.json"), None);
    }
}
