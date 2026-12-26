//! Stratul Tauri: o singură comandă subțire peste `woodcalc-core`, fără logică de calcul.
//! Lista comenzilor e în `woodcalc_core::ipc`, aceeași și pentru testarea în browser.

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
        .setup(|app| {
            // Actualizări automate din GitHub Releases (doar desktop)
            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![command, cancel])
        .run(tauri::generate_context!())
        .expect("eroare la pornirea aplicației");
}
