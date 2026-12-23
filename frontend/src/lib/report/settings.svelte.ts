// Setările generale ale aplicației (firma, proiectantul, logo-ul). Sunt ale utilizatorului, nu ale
// proiectului: se păstrează în localStorage și apar în fiecare breviar.

import type { TitleBlock } from "../export/types";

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
  /** Cartușul planșelor făcut de utilizator; null = cel obișnuit */
  title_block: TitleBlock | null;
}

const KEY = "woodcalc.settings.v1";

export const defaultSettings = (): CompanySettings => ({
  company: "", address: "", registration: "", contact: "", logo: "",
  engineer: "", engineer_title: "ing.", engineer_role: "Proiectant de specialitate", checker: "", title_block: null,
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

/** Un SVG fără viewBox se întinde pe locul lui: i-l punem din lățime și înălțime. */
function withViewBox(src: string): string {
  try {
    const bytes = Uint8Array.from(atob(src.slice(src.indexOf(",") + 1)), (c) => c.charCodeAt(0));
    const svg = new DOMParser().parseFromString(new TextDecoder().decode(bytes), "image/svg+xml").documentElement;
    const w = parseFloat(svg.getAttribute("width") ?? ""), h = parseFloat(svg.getAttribute("height") ?? "");
    if (svg.nodeName !== "svg" || svg.hasAttribute("viewBox") || !(w > 0 && h > 0)) return src;
    svg.setAttribute("viewBox", `0 0 ${w} ${h}`);
    const out = new TextEncoder().encode(new XMLSerializer().serializeToString(svg));
    return `data:image/svg+xml;base64,${btoa(Array.from(out, (b) => String.fromCharCode(b)).join(""))}`;
  } catch {
    return src;
  }
}

/** Citește o imagine și o micșorează la cel mult `max` px pe latura mare, ca să încapă în localStorage. */
export function readLogo(file: File, max = 480): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error);
    reader.onload = () => {
      const src = String(reader.result);
      if (file.type === "image/svg+xml") return resolve(withViewBox(src));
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
