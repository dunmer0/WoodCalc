// Actualizare automată: la pornire se caută o versiune nouă în GitHub Releases (latest.json).
import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

export interface UpdateState {
  available: Update | null;
  progress: number | null;
  error: string;
  /** Versiunea instalată */
  current: string;
  /** Rezultatul ultimei căutări manuale */
  message: string;
  checking: boolean;
}

export const updateState: UpdateState = $state({
  available: null,
  progress: null,
  error: "",
  current: "",
  message: "",
  checking: false,
});

/** La pornire (silențios) sau la cerere (`manual`: spune rezultatul, inclusiv erorile). */
export async function checkForUpdate(manual = false) {
  updateState.checking = true;
  updateState.message = "";
  try {
    updateState.current ||= await getVersion();
    updateState.available = await check();
    if (manual && !updateState.available) updateState.message = `Ai ultima versiune (${updateState.current}).`;
  } catch (e) {
    // fără internet, în browser sau fără Release publicat
    updateState.available = null;
    if (manual) updateState.message = `Nu am putut verifica actualizările: ${e}`;
  } finally {
    updateState.checking = false;
  }
}

export async function installUpdate() {
  const u = updateState.available;
  if (!u) return;
  let total = 0;
  let done = 0;
  updateState.progress = 0;
  try {
    await u.downloadAndInstall((e) => {
      if (e.event === "Started") total = e.data.contentLength ?? 0;
      else if (e.event === "Progress") {
        done += e.data.chunkLength;
        updateState.progress = total ? done / total : null;
      }
    });
    await relaunch();
  } catch (e) {
    updateState.error = String(e);
    updateState.progress = null;
  }
}
