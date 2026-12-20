// Reacțiunile la baza pereților: export CSV pentru aplicația de fundații.
import { ACTION_KINDS, type Action, type WallAnalysis } from "./types";

/** Un perete pentru export: numele, nivelul și capetele din plan (dacă există). */
export interface BaseExportWall {
  name: string;
  level?: string;
  a?: { x: number; y: number };
  b?: { x: number; y: number };
  analysis: WallAnalysis;
}

const kindLabel = (a: Action) => ACTION_KINDS.find((k) => k.id === a.kind)?.label ?? a.kind;
// Excel în română: separator „;”, zecimale cu virgulă
const num = (x: number | null | undefined, d = 3) => (x == null || !Number.isFinite(x) ? "" : x.toFixed(d).replace(".", ","));
const txt = (s: string) => (/[;"\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s);
const line = (cells: (string | number)[]) => cells.map((c) => (typeof c === "number" ? num(c) : txt(c))).join(";");

/** Fișierul CSV cu reacțiunile caracteristice pe acțiuni, forțele concentrate, ancorajele și înfășurătorile. */
export function baseCsv(walls: BaseExportWall[]): string {
  const out: string[] = [];
  const pos = (w: BaseExportWall) => [num(w.a?.x), num(w.a?.y), num(w.b?.x), num(w.b?.y)];
  out.push("# Reacțiuni la baza pereților (la nivelul tălpii inferioare, fără fundație). Valori caracteristice pe acțiuni.");
  out.push("# N în jos [kN/m] uniform pe lungime; N↑ = cu ridicarea acoperișului din vânt; V în planul peretelui [kN]; M răsturnare în plan [kNm]; w perpendicular pe perete [kN/m].");
  out.push(line(["Perete", "Nivel", "x1 [m]", "y1 [m]", "x2 [m]", "y2 [m]", "L [m]", "Acțiune", "Tip", "Grup exclusiv", "N [kN/m]", "N↑ [kN/m]", "V [kN]", "M [kNm]", "w [kN/m]"]));
  for (const w of walls) {
    const b = w.analysis.base;
    if (!b) continue;
    for (const r of b.actions) {
      const a = w.analysis.actions[r.action];
      out.push([txt(w.name), txt(w.level ?? ""), ...pos(w), num(b.length), txt(a.name), txt(kindLabel(a)), txt(a.exclusive_group ?? ""), num(r.n), num(r.n_uplift), num(r.v), num(r.m), num(r.w)].join(";"));
    }
  }
  if (walls.some((w) => w.analysis.base?.points.length)) {
    out.push("");
    out.push("# Forțe concentrate (reazemele grinzilor), coboară prin montanți [kN, în jos]");
    out.push(line(["Perete", "Nivel", "Forța", "x de la capătul 1 [m]", "Acțiune", "P [kN]"]));
    for (const w of walls) for (const p of w.analysis.base?.points ?? []) p.values.forEach((v, i) => {
      if (Math.abs(v) > 1e-9) out.push([txt(w.name), txt(w.level ?? ""), txt(p.name), num(p.x), txt(w.analysis.actions[i].name), num(v)].join(";"));
    });
  }
  if (walls.some((w) => w.analysis.base?.anchors.length)) {
    out.push("");
    out.push("# Ancoraje la răsturnare: ±T la capetele panoului (întindere la un capăt, compresiune la celălalt, după sensul forței) [kN]");
    out.push(line(["Perete", "Nivel", "Panou", "x capăt 1 [m]", "x capăt 2 [m]", "Bucăți", "Acțiune", "±T [kN]", "V panou [kN]"]));
    for (const w of walls) for (const g of w.analysis.base?.anchors ?? []) g.t.forEach((t, i) => {
      if (Math.abs(t) > 1e-9) out.push([txt(w.name), txt(w.level ?? ""), txt(g.label), num(g.x1), num(g.x2), String(g.count), txt(w.analysis.actions[i].name), num(t), num(g.v[i])].join(";"));
    });
  }
  out.push("");
  out.push("# Înfășurători pe grupări (CR 0): valori de calcul; V și M în valoare absolută");
  out.push(line(["Perete", "Nivel", "Grupare", "Extrem", "Combinația", "N [kN/m]", "V [kN]", "M [kNm]", "w [kN/m]"]));
  for (const w of walls) for (const e of w.analysis.base?.envelopes ?? []) {
    out.push([txt(w.name), txt(w.level ?? ""), txt(e.group), txt(e.extreme), txt(e.combination), num(e.n), num(e.v), num(e.m), num(e.w)].join(";"));
  }
  return "\ufeff" + out.join("\r\n") + "\r\n";
}

export function downloadCsv(name: string, csv: string) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([csv], { type: "text/csv;charset=utf-8" }));
  a.download = name.replace(/[\\/:*?"<>|]/g, "_");
  a.click();
  URL.revokeObjectURL(a.href);
}
