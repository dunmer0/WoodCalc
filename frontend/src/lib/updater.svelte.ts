// Actualizare automată: la pornire se caută o versiune nouă în GitHub Releases (latest.json).
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";

export interface UpdateState {
  available: Update | null;
  progress: number | null;
  error: string;
}

export const updateState: UpdateState = $state({ available: null, progress: null, error: "" });

export async function checkForUpdate() {
  try {
    updateState.available = await check();
  } catch {
    // fără internet, în browser sau fără Release publicat: ignorăm
    updateState.available = null;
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
