//! Stratul Tauri: o singură comandă subțire peste `woodcalc-core`, fără logică de calcul.
//! Lista comenzilor e în `woodcalc_core::ipc`, aceeași și pentru testarea în browser.

mod files;
mod report;

use serde_json::Value;

/// `cmd` = numele comenzii, `args` = argumentele ei (obiect JSON), `ticket` = numărul de ordine
/// al cererii. `async`: rulează pe alt fir decât fereastra, așa că nici calculele lungi
/// (dimensionare, ordinul 2) nu blochează aplicația.
#[tauri::command(async)]
fn command(cmd: String, args: Value, ticket: Option<u64>) -> Result<Value, String> {
    woodcalc_core::ipc::run_numbered(ticket, &cmd, &args)
}

/// Oprește calculele cerute înaintea numărului `before` (butonul „Oprește”) și pe cele din
/// `tickets` (calcule al căror rezultat nu mai interesează). Fără `async`, deci pe firul
/// ferestrei: ajunge imediat, chiar când toate firele de calcul sunt ocupate.
#[tauri::command]
fn cancel(before: Option<u64>, tickets: Option<Vec<u64>>) {
    if let Some(before) = before {
        woodcalc_core::ipc::stop_before(before);
    }
    if let Some(tickets) = tickets {
        woodcalc_core::ipc::stop(&tickets);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(files::Session::default())
        .on_window_event(files::on_window_event)
        .setup(|app| {
            // Actualizări automate din GitHub Releases (doar desktop)
            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            command,
            cancel,
            files::project_open,
            files::project_open_recent,
            files::project_save,
            files::project_save_as,
            files::recent_files,
            files::recent_forget,
            files::backup_write,
            files::backup_list,
            files::backup_read,
            files::window_state,
            files::window_close,
            report::report_pdf,
            report::report_docx,
        ])
        .run(tauri::generate_context!())
        .expect("eroare la pornirea aplicației");
}
