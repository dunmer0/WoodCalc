// Planul arhitectului din DXF ca desen de fundal: spre deosebire de importul de bare, se citesc și
// blocurile (oricât de imbricate), arcele, curbele, cotele și textele.
import { cross, scale, unit, type V3 } from "../structure/structure3d";
import { dxfPairs, dxfSection, dxfUnit, headerVar, num, str, type DxfEntity, type Pair } from "../structure/dxfRead";
import { GeoBuilder } from "./build";
import type { BackdropGeo } from "./types";

export interface DxfBackdrop {
  geo: BackdropGeo;
  unit: number | null;
  /** Straturile stinse sau înghețate în desen */
  off: string[];
  skipped: Record<string, number>;
}

/** Textul fișierului: UTF-8 de la AutoCAD 2007 încoace, înainte pagina de cod din antet (ANSI_1250 etc.) */
export function decodeDxf(b: ArrayBuffer): string {
  const head = new TextDecoder("latin1").decode(b.slice(0, 65536));
  const ver = /\$ACADVER\s+1\s+AC(\d+)/.exec(head)?.[1];
  const cp = /\$DWGCODEPAGE\s+3\s+ANSI_(\d+)/i.exec(head)?.[1];
  if (ver && Number(ver) < 1021 && cp) {
    try { return new TextDecoder(`windows-${cp}`).decode(b); } catch { /* pagină de cod necunoscută */ }
  }
  return new TextDecoder().decode(b);
}

/** Transformare afină: coloanele (imaginile axelor) și translația */
type M = [V3, V3, V3, V3];
const I: M = [[1, 0, 0], [0, 1, 0], [0, 0, 1], [0, 0, 0]];
const lin = (m: M, p: V3): V3 => [0, 1, 2].map((k) => m[0][k] * p[0] + m[1][k] * p[1] + m[2][k] * p[2]) as V3;
const app = (m: M, p: V3): V3 => { const q = lin(m, p); return [q[0] + m[3][0], q[1] + m[3][1], q[2] + m[3][2]]; };
const mul = (a: M, b: M): M => [lin(a, b[0]), lin(a, b[1]), lin(a, b[2]), app(a, b[3])];

/** Sistemul propriu al obiectelor plane (direcția de extrudare 210/220/230, regula axei arbitrare) */
function ocs(g: Pair[]): M {
  const n: V3 = [num(g, 210), num(g, 220), num(g, 230, 1)];
  if ((n[0] === 0 && n[1] === 0 && n[2] > 0) || Math.hypot(...n) < 1e-12) return I;
  const N = unit(n);
  const ax = unit(cross(Math.abs(N[0]) < 1 / 64 && Math.abs(N[1]) < 1 / 64 ? [0, 1, 0] : [0, 0, 1], N));
  return [ax, cross(N, ax), N, [0, 0, 0]];
}

const STEP = Math.PI / 24;
/** Punctele unui arc de elipsă c + u·cos t + v·sin t */
function arcPts(c: V3, u: V3, v: V3, a: number, b: number): V3[] {
  const n = Math.min(Math.max(2, Math.ceil(Math.abs(b - a) / STEP)), 96);
  return Array.from({ length: n + 1 }, (_, k) => {
    const t = a + ((b - a) * k) / n, x = Math.cos(t), y = Math.sin(t);
    return [c[0] + u[0] * x + v[0] * y, c[1] + u[1] * x + v[1] * y, c[2] + u[2] * x + v[2] * y] as V3;
  });
}
/** Punctele unui segment de polilinie cu umflătură (bulge = tan(unghi / 4)), fără primul */
function bulgePts(a: V3, b: V3, bulge: number): V3[] {
  const dx = b[0] - a[0], dy = b[1] - a[1], L = Math.hypot(dx, dy);
  if (Math.abs(bulge) < 1e-6 || L < 1e-12) return [b];
  const th = 4 * Math.atan(bulge), h = L / 2 / Math.tan(th / 2);
  const c: V3 = [(a[0] + b[0]) / 2 - (dy / L) * h, (a[1] + b[1]) / 2 + (dx / L) * h, a[2]];
  const r = Math.hypot(a[0] - c[0], a[1] - c[1]), s = Math.atan2(a[1] - c[1], a[0] - c[0]);
  return arcPts(c, [r, 0, 0], [0, r, 0], s, s + th).slice(1);
}
function bulged(pts: { p: V3; b: number }[], closed: boolean): V3[] {
  if (!pts.length) return [];
  const out: V3[] = [pts[0].p];
  for (let i = 0; i + 1 < pts.length; i++) out.push(...bulgePts(pts[i].p, pts[i + 1].p, pts[i].b));
  if (closed && pts.length > 1) out.push(...bulgePts(pts[pts.length - 1].p, pts[0].p, pts[pts.length - 1].b));
  return out;
}
/** Curba spline (de Boor), cu ponderi */
function spline(g: Pair[]): V3[] {
  const deg = num(g, 71, 3), knots: number[] = [], w: number[] = [], ctrl: V3[] = [], fit: V3[] = [];
  for (const [c, v] of g) {
    const x = Number(v);
    if (c === 40) knots.push(x);
    else if (c === 41) w.push(x);
    else if (c === 10) ctrl.push([x, 0, 0]);
    else if (c === 20 && ctrl.length) ctrl[ctrl.length - 1][1] = x;
    else if (c === 30 && ctrl.length) ctrl[ctrl.length - 1][2] = x;
    else if (c === 11) fit.push([x, 0, 0]);
    else if (c === 21 && fit.length) fit[fit.length - 1][1] = x;
    else if (c === 31 && fit.length) fit[fit.length - 1][2] = x;
  }
  const n = ctrl.length;
  if (deg < 1 || n <= deg || knots.length < n + deg + 1) return fit.length > 1 ? fit : ctrl;
  const t0 = knots[deg], t1 = knots[n], N = Math.min(Math.max(8, 6 * (n - deg)), 600), out: V3[] = [];
  for (let k = 0; k <= N; k++) {
    const t = k === N ? t1 : t0 + ((t1 - t0) * k) / N;
    let s = deg;
    while (s < n - 1 && t >= knots[s + 1]) s++;
    const d = Array.from({ length: deg + 1 }, (_, j) => { const q = j + s - deg, W = w[q] ?? 1; return [...scale(ctrl[q], W), W]; });
    for (let r = 1; r <= deg; r++) for (let j = deg; j >= r; j--) {
      const lo = knots[j + s - deg], hi = knots[j + 1 + s - r], a = hi > lo ? (t - lo) / (hi - lo) : 0;
      d[j] = d[j].map((x, q) => (1 - a) * d[j - 1][q] + a * x);
    }
    const [x, y, z, W] = d[deg];
    out.push([x / W, y / W, z / W]);
  }
  return out;
}

const special = (s: string) => s
  .replace(/\\U\+([0-9A-Fa-f]{4})/g, (_, h) => String.fromCharCode(parseInt(h, 16)))
  .replace(/%%d/gi, "°").replace(/%%p/gi, "±").replace(/%%c/gi, "Ø").replace(/%%[uok]/gi, "").replace(/%%%/g, "%");
/** Textul simplu dintr-un MTEXT, pe rânduri */
export function mtextLines(s: string): string[] {
  return special(s)
    .replace(/\\\\/g, "\u0001").replace(/\\([{}])/g, (_, c) => (c === "{" ? "\u0002" : "\u0003"))
    .replace(/\\S([^;]*);/g, (_, x: string) => x.replace(/[#^]/g, "/").trim())
    .replace(/\\[ACFHQTWfp][^;]*;/g, "")
    .replace(/\\[LlOoKk]/g, "").replace(/\\~/g, " ").replace(/[{}]/g, "")
    .split(/\\P|\\X|\n/)
    .map((x) => x.replace(/\u0001/g, "\\").replace(/\u0002/g, "{").replace(/\u0003/g, "}").trim());
}

export function parseBackdropDxf(text: string): DxfBackdrop {
  const pairs = dxfPairs(text);
  const ents = dxfSection(pairs, "ENTITIES");
  if (!ents) throw new Error("Fișierul nu are secțiunea ENTITIES (nu pare un DXF).");
  const out = new GeoBuilder();
  const skipped: Record<string, number> = {};
  const skip = (t: string) => { skipped[t] = (skipped[t] ?? 0) + 1; };

  const off: string[] = [];
  for (const { type, g } of dxfSection(pairs, "TABLES") ?? []) if (type === "LAYER" && (num(g, 70) & 1 || num(g, 62, 7) < 0)) off.push(str(g, 2));

  const blocks = new Map<string, { base: V3; ents: DxfEntity[]; xref: boolean }>();
  let cur: DxfEntity[] | null = null;
  for (const e of dxfSection(pairs, "BLOCKS") ?? []) {
    if (e.type === "BLOCK") { cur = []; blocks.set(str(e.g, 2).toUpperCase(), { base: [num(e.g, 10), num(e.g, 20), num(e.g, 30)], ents: cur, xref: !!(num(e.g, 70) & 4) }); }
    else if (e.type === "ENDBLK") cur = null;
    else cur?.push(e);
  }

  const p3 = (g: Pair[], k = 0): V3 => [num(g, 10 + k), num(g, 20 + k), num(g, 30 + k)];
  const addText = (m: M, layer: number, p: V3, h: number, rotDeg: number, lines: string[], ax: number, up: number) => {
    const a = (rotDeg * Math.PI) / 180, X = lin(m, [Math.cos(a), Math.sin(a), 0]), Y = lin(m, [-Math.sin(a), Math.cos(a), 0]);
    const H = h * Math.hypot(...Y);
    if (!(H > 0)) return;
    lines.forEach((s, k) => {
      if (s) out.texts.push({ p: app(m, [p[0] - Math.sin(a) * (up - k * 1.66 * h), p[1] + Math.cos(a) * (up - k * 1.66 * h), p[2]]), h: H, rot: (Math.atan2(X[1], X[0]) * 180) / Math.PI, s, layer, ax });
    });
  };

  const run = (list: DxfEntity[], m: M, parent: string | null, path: string[]) => {
    for (let e = 0; e < list.length; e++) {
      const { type, g } = list[e];
      // în bloc, stratul „0” înseamnă stratul inserției
      const own = str(g, 8, "0");
      const name = own === "0" && parent !== null ? parent : own;
      const hiddenEnt = num(g, 60) === 1 || (parent === null && num(g, 67) === 1);
      if (type === "POLYLINE") {
        const vs: Pair[][] = [];
        while (list[e + 1]?.type === "VERTEX") vs.push(list[++e].g);
        if (list[e + 1]?.type === "SEQEND") e++;
        if (hiddenEnt) continue;
        const L = out.layer(name), fl = num(g, 70), closed = !!(fl & 1);
        if (fl & 64) {
          // rețea de fețe: întâi vârfurile, apoi fețele cu indici (negativ = muchie ascunsă)
          const pts = vs.filter((v) => num(v, 70) & 64).map((v) => app(m, p3(v)));
          for (const v of vs) if (num(v, 70) & 128 && !(num(v, 70) & 64)) {
            const ids = [71, 72, 73, 74].map((c) => num(v, c)).filter((x) => x !== 0);
            ids.forEach((x, q) => { const a = pts[Math.abs(x) - 1], b = pts[Math.abs(ids[(q + 1) % ids.length]) - 1]; if (x > 0 && a && b) out.polyline(L, [a, b]); });
          }
        } else if (fl & 16) {
          const nm = num(g, 71), nn = num(g, 72), pts = vs.map((v) => app(m, p3(v)));
          for (let i = 0; i < nm; i++) out.polyline(L, pts.slice(i * nn, (i + 1) * nn), !!(fl & 32));
          for (let j = 0; j < nn; j++) out.polyline(L, Array.from({ length: nm }, (_, i) => pts[i * nn + j]).filter(Boolean), closed);
        } else {
          const T = fl & 8 ? m : mul(m, ocs(g)), z = num(g, 30);
          // fără punctele de control ale curbelor netezite
          const pts = vs.filter((v) => !(num(v, 70) & 16)).map((v) => ({ p: [num(v, 10), num(v, 20), fl & 8 ? num(v, 30) : z] as V3, b: fl & 8 ? 0 : num(v, 42) }));
          out.polyline(L, bulged(pts, closed).map((p) => app(T, p)));
        }
        continue;
      }
      if (hiddenEnt) continue;
      const L = () => out.layer(name);
      switch (type) {
        case "LINE": out.polyline(L(), [app(m, p3(g)), app(m, p3(g, 1))]); break;
        case "LWPOLYLINE": {
          const T = mul(m, ocs(g)), z = num(g, 38), pts: { p: V3; b: number }[] = [];
          for (const [c, v] of g) {
            if (c === 10) pts.push({ p: [Number(v), 0, z], b: 0 });
            else if (c === 20 && pts.length) pts[pts.length - 1].p[1] = Number(v);
            else if (c === 42 && pts.length) pts[pts.length - 1].b = Number(v);
          }
          out.polyline(L(), bulged(pts, !!(num(g, 70) & 1)).map((p) => app(T, p)));
          break;
        }
        case "CIRCLE":
        case "ARC": {
          const T = mul(m, ocs(g)), r = num(g, 40), a = type === "ARC" ? (num(g, 50) * Math.PI) / 180 : 0;
          let b = type === "ARC" ? (num(g, 51) * Math.PI) / 180 : 2 * Math.PI;
          if (b <= a) b += 2 * Math.PI;
          out.polyline(L(), arcPts(p3(g), [r, 0, 0], [0, r, 0], a, b).map((p) => app(T, p)));
          break;
        }
        case "ELLIPSE": {
          const u = p3(g, 1), n: V3 = [num(g, 210), num(g, 220), num(g, 230, 1)], v = scale(cross(unit(n), u), num(g, 40, 1));
          const a = num(g, 41);
          let b = num(g, 42, 2 * Math.PI);
          if (b <= a) b += 2 * Math.PI;
          out.polyline(L(), arcPts(p3(g), u, v, a, b).map((p) => app(m, p)));
          break;
        }
        case "SPLINE": out.polyline(L(), spline(g).map((p) => app(m, p))); break;
        case "3DFACE":
        case "SOLID":
        case "TRACE": {
          const T = type === "3DFACE" ? m : mul(m, ocs(g));
          const q = (type === "3DFACE" ? [0, 1, 2, 3] : [0, 1, 3, 2]).map((k) => app(T, p3(g, k)));
          out.polyline(L(), q.filter((p, k) => k === 0 || Math.hypot(p[0] - q[k - 1][0], p[1] - q[k - 1][1], p[2] - q[k - 1][2]) > 1e-9), true);
          break;
        }
        case "LEADER": {
          const pts: V3[] = [];
          for (const [c, v] of g) { if (c === 10) pts.push([Number(v), 0, 0]); else if (c === 20 && pts.length) pts[pts.length - 1][1] = Number(v); else if (c === 30 && pts.length) pts[pts.length - 1][2] = Number(v); }
          out.polyline(L(), pts.map((p) => app(m, p)));
          break;
        }
        case "INSERT":
        case "DIMENSION": {
          const key = str(g, 2).toUpperCase(), b = blocks.get(key);
          if (!b || path.includes(key) || path.length > 16) { skip(type === "INSERT" ? "bloc lipsă" : "cotă fără desen"); break; }
          if (b.xref && !b.ents.length) { skip("referință externă (XREF)"); break; }
          if (type === "DIMENSION") { run(b.ents, m, name, [...path, key]); break; }
          const a = (num(g, 50) * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a), S: V3 = [num(g, 41, 1), num(g, 42, 1), num(g, 43, 1)];
          const nc = Math.min(Math.max(num(g, 70, 1), 1), 500), nr = Math.min(Math.max(num(g, 71, 1), 1), 500), dc = num(g, 44), dr = num(g, 45), O = ocs(g), at = p3(g);
          for (let i = 0; i < nc; i++) for (let j = 0; j < nr; j++) {
            const T: M = [[c * S[0], s * S[0], 0], [-s * S[1], c * S[1], 0], [0, 0, S[2]], [at[0] + c * i * dc - s * j * dr, at[1] + s * i * dc + c * j * dr, at[2]]];
            run(b.ents, mul(mul(m, mul(O, T)), [[1, 0, 0], [0, 1, 0], [0, 0, 1], scale(b.base, -1)]), name, [...path, key]);
          }
          break;
        }
        case "ATTRIB":
          if (num(g, 70) & 1) break;
        // falls through
        case "TEXT": {
          const h = num(g, 72), v = num(g, type === "TEXT" ? 73 : 74), aligned = h !== 0 || v !== 0;
          const T = mul(m, ocs(g)), H = num(g, 40, 1);
          addText(T, L(), p3(g, aligned && h !== 3 && h !== 5 ? 1 : 0), H, num(g, 50), [special(str(g, 1))], h === 1 || h === 4 ? 0.5 : h === 2 ? 1 : 0, h === 4 || v === 2 ? -H / 2 : v === 3 ? -H : 0);
          break;
        }
        case "MTEXT": {
          const s = g.filter(([c]) => c === 3).map(([, v]) => v).join("") + str(g, 1), lines = mtextLines(s), H = num(g, 40, 1), at = num(g, 71, 1);
          const dir: V3 = [num(g, 11), num(g, 21), 0];
          const rot = dir[0] || dir[1] ? (Math.atan2(dir[1], dir[0]) * 180) / Math.PI : num(g, 50);
          const total = H * (1 + 1.66 * (lines.length - 1)), row = Math.floor((at - 1) / 3);
          addText(m, L(), p3(g), H, rot, lines, ((at - 1) % 3) / 2, -H + (row === 1 ? total / 2 : row === 2 ? total : 0));
          break;
        }
        case "ATTDEF": case "VIEWPORT": case "SEQEND": case "POINT": case "XLINE": case "RAY": break;
        case "HATCH": skip("hașură"); break;
        default: skip(type);
      }
    }
  };
  run(ents, I, null, []);
  const geo = out.finish();
  if (!geo.seg.length) throw new Error("Desenul nu are linii în spațiul model.");
  return { geo, unit: dxfUnit(pairs) ?? (headerVar(pairs, "$MEASUREMENT") === "0" ? 0.0254 : null), off: off.filter((l) => geo.layers.includes(l)), skipped };
}
