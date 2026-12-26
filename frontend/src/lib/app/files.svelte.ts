// Proiectul ca fișier pe calculator: deschidere și salvare cu dialogurile Windows, fișiere
// recente, copii de siguranță pe disc și întrebarea „Salvezi?” înainte de a pierde ceva.
// Partea de disc e în Rust (`app/src-tauri/src/files.rs`, `crates/wc-files`). În browser, fără
// fereastra aplicației, rămâne varianta veche: fișierul se descarcă / se alege cu <input>.
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { exportProject, hasContentNow, loadProjectText, newProject, openLastProject, projectFileName, projectFileText, store } from "../project.svelte";
import { recordChange, resetHistory } from "./history.svelte";
import { inputCount, withoutResults } from "./input";

/** Aplicația rulează în fereastra ei (Tauri), nu în browser. */
export const desktop = isTauri();

export interface RecentFile { path: string; used: number; missing: boolean }
export type BackupKind = "unsaved" | "saved" | "previous";
export interface BackupInfo { id: string; name: string; kind: BackupKind; saved: number; size: number }
export interface BackupList { dir: string; items: BackupInfo[] }
export type UnsavedAnswer = "save" | "discard" | "cancel";

export const file = $state({
  /** Fișierul de lucru; `null` = proiectul nu a fost salvat încă nicăieri */
  path: null as string | null,
  /** Are modificări care nu sunt în fișier */
  dirty: false,
  error: "",
  /** Mesaj scurt după o salvare reușită */
  note: "",
  /** Întrebarea „Salvezi modificările?” cât e pe ecran */
  ask: null as null | { answer: (a: UnsavedAnswer) => void },
});

/** Numele fișierului dintr-o cale (Windows sau Unix). */
export const baseName = (path: string) => path.split(/[\\/]/).pop() ?? path;
/** Dosarul unei căi. */
export const dirName = (path: string) => path.replace(/[\\/][^\\/]*$/, "");

/** Proiectul de acum (text, vezi `projectChanged`) și cel din fișier, fără utilizările ținute minte. */
let current = "";
let saved = "";
/** Gesturile utilizatorului văzute la ultima schimbare (vezi `input.ts`). */
let seenInput = 0;
/** Numărul sesiunii de lucru: o copie de siguranță pe sesiune. */
let session = Date.now();
let backupTimer: ReturnType<typeof setTimeout> | undefined;
let noteTimer: ReturnType<typeof setTimeout> | undefined;
/** După cât timp de la o modificare se scrie copia de siguranță [ms]. */
const BACKUP_MS = 3000;

/**
 * Proiectul ca text, în două bucăți: imaginile breviarului (mari) și restul. După ele se vede
 * ce s-a schimbat; imaginile nu se copiază în pașii de anulare.
 */
export function projectTexts() {
  const p = store.project;
  return { body: JSON.stringify({ ...p, report: { ...p.report, images: undefined } }), images: JSON.stringify(p.report?.images ?? null) };
}

/** De chemat la fiecare schimbare a proiectului (din `App.svelte`), cu textele din `projectTexts`. */
export function projectChanged({ body, images }: ReturnType<typeof projectTexts>) {
  recordChange(body);
  current = withoutResults(body) + images;
  const byUser = inputCount() !== seenInput;
  seenInput = inputCount();
  // Ce schimbă aplicația singură cât proiectul e nemodificat (structura 3D refăcută din
  // șarpantă) nu e o modificare de salvat.
  if (!file.dirty && !byUser) saved = current;
  file.dirty = current !== saved;
  if (desktop && hasContentNow()) {
    clearTimeout(backupTimer);
    backupTimer = setTimeout(writeBackup, BACKUP_MS);
  }
}

async function writeBackup() {
  clearTimeout(backupTimer);
  if (!desktop || !hasContentNow()) return;
  try {
    const contents = JSON.stringify($state.snapshot(store.project));
    await invoke("backup_write", { session, name: store.project.name, contents, saved: !file.dirty && file.path !== null });
  } catch (e) {
    file.error = String(e);
  }
}

/** Alt proiect în lucru: comparația, istoria și copia de siguranță pornesc de la el. */
function started(path: string | null, unsaved = false) {
  file.path = path;
  file.error = "";
  session = Date.now();
  // starea de acum e cea cu care se compară și de la care pornește anularea
  const texts = projectTexts();
  resetHistory();
  recordChange(texts.body);
  current = withoutResults(texts.body) + texts.images;
  saved = unsaved ? "" : current;
  seenInput = inputCount();
  file.dirty = unsaved;
}
// proiectul gol de la pornire
started(null);

function note(text: string) {
  file.note = text;
  clearTimeout(noteTimer);
  noteTimer = setTimeout(() => (file.note = ""), 4000);
}

/** Proiectul are modificări care s-ar pierde? */
const atRisk = () => file.dirty && hasContentNow();

/**
 * Înainte de a închide proiectul de acum: dacă are modificări nesalvate, întreabă. Întoarce
 * `true` dacă se poate merge mai departe (salvat sau „nu salva”).
 */
export async function guardUnsaved(): Promise<boolean> {
  if (!atRisk()) return true;
  // orice ar răspunde, starea de acum ajunge întâi în copia de siguranță
  await writeBackup();
  if (!desktop) return confirm("Proiectul deschis are modificări nesalvate și se închide. Continui fără să salvezi?");
  const answer = await new Promise<UnsavedAnswer>((resolve) => (file.ask = { answer: resolve }));
  file.ask = null;
  if (answer === "cancel") return false;
  if (answer === "discard") return true;
  return saveProject();
}

async function attempt<T>(what: () => Promise<T>, fallback: T): Promise<T> {
  try {
    file.error = "";
    return await what();
  } catch (e) {
    file.error = String(e);
    return fallback;
  }
}

async function load(opened: { path: string; contents: string }) {
  await loadProjectText(opened.contents);
  started(opened.path);
}

export async function startNewProject() {
  if (!(await guardUnsaved())) return;
  newProject();
  started(null);
}

/** În browser: redeschide salvarea automată de data trecută. */
export async function reopenLastProject() {
  if (!(await guardUnsaved())) return;
  openLastProject();
  started(null);
}

/** „Deschide proiect…” (doar în fereastra aplicației). */
export async function openProjectFile() {
  if (!(await guardUnsaved())) return;
  await attempt(async () => {
    const opened = await invoke<{ path: string; contents: string } | null>("project_open");
    if (opened) await load(opened);
  }, undefined);
}

export async function openRecentFile(path: string) {
  if (!(await guardUnsaved())) return;
  await attempt(async () => load(await invoke("project_open_recent", { path })), undefined);
}

/** Proiectul ales cu <input type="file"> (în browser). */
export async function openBrowserFile(f: File) {
  await attempt(async () => {
    await loadProjectText(await f.text());
    started(null);
  }, undefined);
}

/** „Salvează”: în fișierul de lucru; fără el, întreabă unde. Întoarce `true` dacă s-a salvat. */
export async function saveProject(): Promise<boolean> {
  if (!desktop) {
    await exportProject();
    markSaved();
    return true;
  }
  if (!file.path) return saveProjectAs();
  const path = file.path;
  return attempt(async () => {
    await invoke("project_save", { path, contents: await projectFileText() });
    markSaved();
    note(`Salvat în ${baseName(path)}`);
    return true;
  }, false);
}

/** „Salvează ca…”: dialogul Windows. Întoarce `true` dacă s-a salvat. */
export async function saveProjectAs(): Promise<boolean> {
  if (!desktop) return saveProject();
  return attempt(async () => {
    const path = await invoke<string | null>("project_save_as", { name: projectFileName(), contents: await projectFileText() });
    if (!path) return false;
    file.path = path;
    markSaved();
    note(`Salvat în ${baseName(path)}`);
    return true;
  }, false);
}

function markSaved() {
  saved = current;
  file.dirty = false;
  void writeBackup();
}

export const recentFiles = () => (desktop ? invoke<RecentFile[]>("recent_files").catch(() => []) : Promise.resolve([]));
export const forgetRecent = (path: string) => invoke("recent_forget", { path }).catch(() => {});
export const backupList = () => invoke<BackupList>("backup_list");

/** Deschide o copie de siguranță ca proiect nesalvat (la „Salvează” întreabă unde). */
export async function openBackup(id: string): Promise<boolean> {
  if (!(await guardUnsaved())) return false;
  return attempt(async () => {
    await loadProjectText(await invoke<string>("backup_read", { id }));
    started(null, true);
    return true;
  }, false);
}

/** Titlul ferestrei și dacă închiderea ei trebuie să întrebe întâi. */
export function syncWindow(projectName: string) {
  if (!desktop) return;
  const what = file.path ? baseName(file.path) : projectName || "Proiect nou";
  void invoke("window_state", { title: `${file.dirty ? "● " : ""}${what} – WoodCalc`, unsaved: atRisk() }).catch(() => {});
}

if (desktop) {
  // fereastra se închide cu modificări nesalvate: Rust o ține deschisă și întreabă aici
  void listen("close-asked", async () => {
    if (file.ask) return;
    if (await guardUnsaved()) {
      clearTimeout(backupTimer);
      await invoke("window_close");
    }
  });
}

/** Ctrl+S, Ctrl+Shift+S, Ctrl+O, Ctrl+N. Întoarce `true` dacă a tratat tasta. */
export function fileKey(e: KeyboardEvent): boolean {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return false;
  const k = e.key.toLowerCase();
  if (k === "s") {
    e.preventDefault();
    void (e.shiftKey ? saveProjectAs() : saveProject());
    return true;
  }
  if (!desktop || e.shiftKey || file.ask) return false;
  if (k === "o") {
    e.preventDefault();
    void openProjectFile();
    return true;
  }
  if (k === "n") {
    e.preventDefault();
    void startNewProject();
    return true;
  }
  return false;
}
