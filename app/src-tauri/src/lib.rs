//! Stratul Tauri: o singură comandă subțire peste `woodcalc-core`, fără logică de calcul.
//! Lista comenzilor e în `woodcalc_core::ipc`, aceeași și pentru testarea în browser.

use serde_json::Value;

/// `cmd` = numele comenzii, `args` = argumentele ei (obiect JSON). `async`: rulează pe alt fir
/// decât fereastra, așa că nici calculele lungi (dimensionare, ordinul 2) nu blochează aplicația.
#[tauri::command(async)]
fn command(cmd: String, args: Value) -> Result<Value, String> {
    woodcalc_core::ipc::run(&cmd, &args)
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
        .invoke_handler(tauri::generate_handler![command])
        .run(tauri::generate_context!())
        .expect("eroare la pornirea aplicației");
}
