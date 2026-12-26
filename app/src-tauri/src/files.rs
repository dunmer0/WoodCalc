//! Proiectul ca fișier pe calculator: dialogurile Windows de deschidere și salvare, fișierele
//! recente și copiile de siguranță. Scrierea și listele sunt în `wc-files`; aici e doar legătura
//! cu fereastra și cu dosarul aplicației.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, Window, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use wc_files::{write_atomic, BackupInfo, Backups, Recent, RecentFile};

const EXT: &str = ".woodcalc.json";

/// Ce ține minte aplicația cât e deschisă.
#[derive(Default)]
pub struct Session {
    /// Fișierele alese de utilizator în dialoguri: doar în ele (și în cele recente) se scrie
    /// fără dialog.
    chosen: Mutex<HashSet<PathBuf>>,
    /// Proiectul are modificări nesalvate: închiderea ferestrei întreabă întâi.
    unsaved: AtomicBool,
}

/// Un proiect citit de pe disc.
#[derive(Serialize)]
pub struct Opened {
    path: String,
    contents: String,
}

/// Dosarul aplicației (pe Windows: `%APPDATA%\ro.woodcalc.desktop`).
fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("Nu găsesc dosarul aplicației: {e}"))
}

fn recent(app: &AppHandle) -> Result<Recent, String> {
    Ok(Recent::new(data_dir(app)?.join("recente.json")))
}

fn backups(app: &AppHandle) -> Result<Backups, String> {
    Ok(Backups::new(data_dir(app)?.join("copii-de-siguranta")))
}

fn read(path: &Path) -> Result<Opened, String> {
    let contents = std::fs::read_to_string(path)
        .map_err(|e| format!("Nu pot citi „{}”: {e}", path.display()))?;
    Ok(Opened {
        path: path.to_string_lossy().into_owned(),
        contents,
    })
}

/// Fișierul devine cel de lucru: se poate salva peste el și apare primul la „recente”.
fn adopt(app: &AppHandle, session: &Session, path: &Path) {
    session.chosen.lock().unwrap().insert(path.to_path_buf());
    // lista de recente e o comoditate: dacă nu se poate scrie, proiectul tot se deschide
    if let Ok(recent) = recent(app) {
        let _ = recent.remember(path);
    }
}

/// „Deschide proiect…”: dialogul Windows, apoi conținutul fișierului ales. `None` = renunțat.
#[tauri::command(async)]
pub fn project_open(
    app: AppHandle,
    window: WebviewWindow,
    session: State<Session>,
) -> Result<Option<Opened>, String> {
    let picked = app
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Deschide proiect")
        .add_filter("Proiect WoodCalc", &["json"])
        .blocking_pick_file();
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let opened = read(&path)?;
    adopt(&app, &session, &path);
    Ok(Some(opened))
}

/// Deschide un fișier din lista celor recente.
#[tauri::command(async)]
pub fn project_open_recent(
    app: AppHandle,
    session: State<Session>,
    path: String,
) -> Result<Opened, String> {
    let path = PathBuf::from(path);
    if !recent(&app)?.knows(&path) {
        return Err("Fișierul nu e în lista celor recente.".into());
    }
    let opened = read(&path)?;
    adopt(&app, &session, &path);
    Ok(opened)
}

/// „Salvează”: scrie peste fișierul de lucru. Versiunea de dinainte rămâne între copiile de
/// siguranță.
#[tauri::command(async)]
pub fn project_save(
    app: AppHandle,
    session: State<Session>,
    path: String,
    contents: String,
) -> Result<(), String> {
    let path = PathBuf::from(path);
    let known = session.chosen.lock().unwrap().contains(&path) || recent(&app)?.knows(&path);
    if !known {
        return Err("Fișierul nu a fost ales de tine; folosește „Salvează ca…”.".into());
    }
    write_project(&app, &session, &path, &contents)
}

/// „Salvează ca…”: dialogul Windows, apoi scrierea. Întoarce calea aleasă; `None` = renunțat.
#[tauri::command(async)]
pub fn project_save_as(
    app: AppHandle,
    window: WebviewWindow,
    session: State<Session>,
    name: String,
    contents: String,
) -> Result<Option<String>, String> {
    let picked = app
        .dialog()
        .file()
        .set_parent(&window)
        .set_title("Salvează proiectul")
        .add_filter("Proiect WoodCalc", &["json"])
        .set_file_name(format!("{name}{EXT}"))
        .blocking_save_file();
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = with_extension(picked.into_path().map_err(|e| e.to_string())?);
    write_project(&app, &session, &path, &contents)?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// Numele tastat fără extensie primește `.woodcalc.json`; `.json` simplu se lasă cum e.
fn with_extension(path: PathBuf) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name.ends_with(".json") {
        return path;
    }
    let mut os = path.into_os_string();
    os.push(EXT);
    PathBuf::from(os)
}

fn write_project(
    app: &AppHandle,
    session: &Session,
    path: &Path,
    contents: &str,
) -> Result<(), String> {
    // copia versiunii vechi e o plasă de siguranță: lipsa ei nu oprește salvarea
    if let Ok(backups) = backups(app) {
        let _ = backups.keep_previous(path);
    }
    write_atomic(path, contents.as_bytes())
        .map_err(|e| format!("Nu pot salva în „{}”: {e}", path.display()))?;
    adopt(app, session, path);
    Ok(())
}

#[tauri::command(async)]
pub fn recent_files(app: AppHandle) -> Result<Vec<RecentFile>, String> {
    Ok(recent(&app)?.list())
}

#[tauri::command(async)]
pub fn recent_forget(app: AppHandle, path: String) -> Result<(), String> {
    recent(&app)?
        .forget(Path::new(&path))
        .map_err(|e| e.to_string())
}

/// Copia de siguranță a proiectului în lucru (o cheamă interfața la câteva secunde după o
/// modificare). `saved` = proiectul e la fel cu fișierul lui.
#[tauri::command(async)]
pub fn backup_write(
    app: AppHandle,
    session: u64,
    name: String,
    contents: String,
    saved: bool,
) -> Result<(), String> {
    backups(&app)?
        .write_session(session, &name, &contents, saved)
        .map_err(|e| format!("Nu pot scrie copia de siguranță: {e}"))
}

/// Copiile de siguranță și dosarul lor.
#[derive(Serialize)]
pub struct BackupList {
    dir: String,
    items: Vec<BackupInfo>,
}

#[tauri::command(async)]
pub fn backup_list(app: AppHandle) -> Result<BackupList, String> {
    let backups = backups(&app)?;
    Ok(BackupList {
        dir: backups.dir().to_string_lossy().into_owned(),
        items: backups.list(),
    })
}

#[tauri::command(async)]
pub fn backup_read(app: AppHandle, id: String) -> Result<String, String> {
    backups(&app)?
        .read(&id)
        .map_err(|e| format!("Nu pot citi copia de siguranță: {e}"))
}

/// Titlul ferestrei (numele fișierului și semnul de „nesalvat”) și dacă închiderea trebuie să
/// întrebe întâi.
#[tauri::command]
pub fn window_state(window: WebviewWindow, session: State<Session>, title: String, unsaved: bool) {
    session.unsaved.store(unsaved, Ordering::Relaxed);
    let _ = window.set_title(&title);
}

/// Închide fereastra fără alte întrebări (interfața a întrebat deja).
#[tauri::command]
pub fn window_close(window: WebviewWindow, session: State<Session>) {
    session.unsaved.store(false, Ordering::Relaxed);
    let _ = window.destroy();
}

/// Numele evenimentului trimis interfeței când utilizatorul închide fereastra cu modificări
/// nesalvate.
const CLOSE_ASKED: &str = "close-asked";

/// La închiderea ferestrei cu modificări nesalvate: fereastra rămâne deschisă și interfața
/// întreabă „Salvezi?”. Fără modificări, se închide ca de obicei.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        let session = window.state::<Session>();
        if session.unsaved.load(Ordering::Relaxed) && window.emit(CLOSE_ASKED, ()).is_ok() {
            api.prevent_close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_names_get_the_project_extension() {
        let ext = |p: &str| {
            with_extension(PathBuf::from(p))
                .to_string_lossy()
                .into_owned()
        };
        assert_eq!(ext("C:/p/Casa"), "C:/p/Casa.woodcalc.json");
        assert_eq!(ext("C:/p/Casa.woodcalc.json"), "C:/p/Casa.woodcalc.json");
        assert_eq!(ext("C:/p/Casa.JSON"), "C:/p/Casa.JSON");
        assert_eq!(ext("C:/p/Casa v1.2"), "C:/p/Casa v1.2.woodcalc.json");
    }
}
