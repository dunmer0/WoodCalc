// Imaginile 3D pentru breviar: vederea deschisă în panoul central, așa cum se vede, cu valorile scrise pe ea.
import { store } from "../project.svelte";

export interface ReportImage { id: string; src: string; caption: string; on: boolean }

/** Lățimea maximă a imaginii păstrate în proiect [px] */
const MAX_W = 1400;

/** Vederea 3D vizibilă cea mai mare (null = nu e niciuna deschisă) */
function visibleCanvas(): HTMLCanvasElement | null {
  const area = (c: HTMLCanvasElement) => { const r = c.getBoundingClientRect(); return r.width * r.height; };
  const all = [...document.querySelectorAll<HTMLCanvasElement>("main.center canvas")].filter((c) => area(c) > 100 * 100);
  return all.sort((a, b) => area(b) - area(a))[0] ?? null;
}

function viewName(): string {
  const p = store.project, { kind, index } = store.view;
  if (kind === "structure") return p.structures?.[index]?.spec.name ?? "Structură 3D";
  if (kind === "joint") return p.joints[index]?.name ?? "Îmbinare";
  if (kind === "building") return "Clădirea";
  return "Vedere 3D";
}

/** Adaugă vederea 3D curentă la imaginile breviarului; întoarce mesajul pentru utilizator. */
export function captureView(): { ok: boolean; text: string } {
  const c = visibleCanvas();
  if (!c) return { ok: false, text: "Deschide întâi o vedere 3D (o structură 3D sau planul clădirii pe „3D”)." };
  const box = c.getBoundingClientRect();
  const k = Math.min(MAX_W, c.width) / box.width;
  const out = document.createElement("canvas");
  out.width = Math.round(box.width * k);
  out.height = Math.round(box.height * k);
  const g = out.getContext("2d")!;
  g.fillStyle = "#fff";
  g.fillRect(0, 0, out.width, out.height);
  g.drawImage(c, 0, 0, out.width, out.height);
  // etichetele sunt HTML peste vedere
  g.textAlign = "center";
  g.textBaseline = "middle";
  for (const e of c.parentElement?.querySelectorAll<HTMLElement>(".vlabel") ?? []) {
    const r = e.getBoundingClientRect(), s = getComputedStyle(e);
    const x = (r.left - box.left) * k, y = (r.top - box.top) * k;
    g.fillStyle = s.backgroundColor;
    g.fillRect(x, y, r.width * k, r.height * k);
    g.fillStyle = s.color;
    g.font = `${parseFloat(s.fontSize) * k}px ${s.fontFamily}`;
    g.fillText(e.textContent ?? "", x + (r.width * k) / 2, y + (r.height * k) / 2);
  }
  store.project.report.images ??= [];
  const list = store.project.report.images;
  list.push({ id: crypto.randomUUID(), src: out.toDataURL("image/jpeg", 0.85), caption: viewName(), on: true });
  return { ok: true, text: `Imaginea e în breviar (${list.length} în total). Titlul și ordinea le schimbi în „Breviar PDF”.` };
}
