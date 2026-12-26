//! Breviarul ca fișier: PDF scris direct, fără fereastra de tipărire, și document Word.
//!
//! PDF:
//! Documentul e cel din fereastra aplicației (aceleași reguli CSS de tipărire, cu antetul și
//! numerotarea paginilor), pe care WebView2 îl tipărește într-un fișier PDF. Merge doar pe
//! Windows; în rest interfața rămâne la fereastra de tipărire.
//!
//! Word: interfața trimite documentul ca listă de paragrafe, tabele și imagini, iar `wc-docx`
//! scrie fișierul.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// „Salvează PDF”: dialogul Windows, apoi tipărirea paginii în fișierul ales. Interfața are deja
/// breviarul pe ecran. Întoarce calea; `None` = renunțat.
#[tauri::command(async)]
pub fn report_pdf(
    app: AppHandle,
    window: WebviewWindow,
    name: String,
) -> Result<Option<String>, String> {
    if !cfg!(windows) {
        return Err("Salvarea directă ca PDF merge doar pe Windows.".into());
    }
    let Some(path) = ask_where(&app, &window, &name, "PDF", "pdf") else {
        return Ok(None);
    };
    print_to_pdf(&window, &path)?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// „Salvează Word”: dialogul Windows, apoi fișierul `.docx`. Întoarce calea; `None` = renunțat.
#[tauri::command(async)]
pub fn report_docx(
    app: AppHandle,
    window: WebviewWindow,
    name: String,
    document: wc_docx::Document,
) -> Result<Option<String>, String> {
    let Some(path) = ask_where(&app, &window, &name, "Document Word", "docx") else {
        return Ok(None);
    };
    let bytes = wc_docx::write(&document).map_err(|e| format!("Documentul Word: {e}"))?;
    wc_files::write_atomic(&path, &bytes)
        .map_err(|e| format!("Nu pot salva în „{}”: {e}", path.display()))?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// Dialogul „Salvează ca” pentru un document cu extensia `ext`; numele tastat fără extensie o
/// primește.
fn ask_where(
    app: &AppHandle,
    window: &WebviewWindow,
    name: &str,
    kind: &str,
    ext: &str,
) -> Option<PathBuf> {
    let picked = app
        .dialog()
        .file()
        .set_parent(window)
        .set_title("Salvează breviarul")
        .add_filter(kind, &[ext])
        .set_file_name(format!("{name}.{ext}"))
        .blocking_save_file()?;
    let path = picked.into_path().ok()?;
    let has_ext = path
        .extension()
        .is_some_and(|e| e.to_string_lossy().eq_ignore_ascii_case(ext));
    Some(if has_ext {
        path
    } else {
        let mut os = path.into_os_string();
        os.push(format!(".{ext}"));
        PathBuf::from(os)
    })
}

/// Marginile paginii A4 din breviar [mm]: sus, dreapta, jos, stânga. Aceleași ca în regula
/// CSS `@page` a documentului (`ReportDialog.svelte`).
#[cfg(windows)]
const MARGINS_MM: [f64; 4] = [18.0, 14.0, 16.0, 18.0];

#[cfg(windows)]
fn print_to_pdf(window: &WebviewWindow, path: &Path) -> Result<(), String> {
    use std::sync::mpsc;
    use std::time::Duration;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment6, ICoreWebView2_7, COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use windows::core::{Interface, HSTRING};

    const INCH: f64 = 25.4;
    let (tx, rx) = mpsc::channel::<Result<(), String>>();
    let target = path.to_path_buf();
    window
        .with_webview(move |webview| {
            let done = tx.clone();
            // SAFETY: apeluri COM pe firul ferestrei (acolo rulează `with_webview`), pe
            // obiecte WebView2 care trăiesc cât fereastra.
            let started = (|| -> windows::core::Result<()> {
                unsafe {
                    let core: ICoreWebView2_7 = webview.controller().CoreWebView2()?.cast()?;
                    let environment: ICoreWebView2Environment6 = webview.environment().cast()?;
                    let settings = environment.CreatePrintSettings()?;
                    settings.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT)?;
                    settings.SetPageWidth(210.0 / INCH)?;
                    settings.SetPageHeight(297.0 / INCH)?;
                    let [top, right, bottom, left] = MARGINS_MM;
                    settings.SetMarginTop(top / INCH)?;
                    settings.SetMarginRight(right / INCH)?;
                    settings.SetMarginBottom(bottom / INCH)?;
                    settings.SetMarginLeft(left / INCH)?;
                    settings.SetScaleFactor(1.0)?;
                    // fondurile rândurilor din tabele; antetul e cel din CSS, nu al browserului
                    settings.SetShouldPrintBackgrounds(true)?;
                    settings.SetShouldPrintHeaderAndFooter(false)?;
                    let handler =
                        PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
                            let outcome = match result {
                                Ok(()) if ok => Ok(()),
                                Ok(()) => {
                                    Err("fișierul nu a putut fi scris (e deschis în alt program?)"
                                        .to_string())
                                }
                                Err(e) => Err(e.message()),
                            };
                            let _ = done.send(outcome);
                            Ok(())
                        }));
                    core.PrintToPdf(&HSTRING::from(target.as_os_str()), &settings, &handler)
                }
            })();
            if let Err(e) = started {
                let _ = tx.send(Err(e.message()));
            }
        })
        .map_err(|e| format!("Nu pot ajunge la fereastră: {e}"))?;

    match rx.recv_timeout(Duration::from_secs(300)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(why)) => Err(format!("PDF-ul nu s-a putut scrie: {why}")),
        Err(_) => Err("PDF-ul nu s-a terminat de scris în 5 minute.".into()),
    }
}

#[cfg(not(windows))]
fn print_to_pdf(_window: &WebviewWindow, _path: &Path) -> Result<(), String> {
    Err("Salvarea directă ca PDF merge doar pe Windows.".into())
}
