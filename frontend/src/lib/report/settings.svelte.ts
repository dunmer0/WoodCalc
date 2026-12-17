// Setările generale ale aplicației (firma, proiectantul, logo-ul). Sunt ale utilizatorului, nu ale
// proiectului: se păstrează în localStorage și apar în fiecare breviar.

export interface CompanySettings {
  company: string;
  address: string;
  /** CUI / nr. Registrul Comerțului */
  registration: string;
  contact: string;
  /** Logo ca data URL (PNG / JPEG redimensionat) */
  logo: string;
  engineer: string;
  /** ex. „ing.”, „dr. ing.” */
  engineer_title: string;
  /** ex. „Proiectant de specialitate”, nr. atestat */
  engineer_role: string;
  checker: string;
}

const KEY = "woodcalc.settings.v1";

export const defaultSettings = (): CompanySettings => ({
  company: "", address: "", registration: "", contact: "", logo: "",
  engineer: "", engineer_title: "ing.", engineer_role: "Proiectant de specialitate", checker: "",
});

function load(): CompanySettings {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) return { ...defaultSettings(), ...JSON.parse(raw) };
  } catch {
    /* setări corupte */
  }
  return defaultSettings();
}

export const settings = $state<{ value: CompanySettings }>({ value: load() });

export function saveSettings() {
  try {
    localStorage.setItem(KEY, JSON.stringify($state.snapshot(settings.value)));
  } catch {
    /* fără spațiu (logo prea mare) */
  }
}

/** Citește o imagine și o micșorează la cel mult `max` px pe latura mare, ca să încapă în localStorage. */
export function readLogo(file: File, max = 480): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error);
    reader.onload = () => {
      const src = String(reader.result);
      if (file.type === "image/svg+xml") return resolve(src);
      const img = new Image();
      img.onerror = () => reject(new Error("Imaginea nu poate fi citită"));
      img.onload = () => {
        const k = Math.min(1, max / Math.max(img.width, img.height));
        const c = document.createElement("canvas");
        c.width = Math.round(img.width * k);
        c.height = Math.round(img.height * k);
        c.getContext("2d")!.drawImage(img, 0, 0, c.width, c.height);
        resolve(c.toDataURL("image/png"));
      };
      img.src = src;
    };
    reader.readAsDataURL(file);
  });
}
