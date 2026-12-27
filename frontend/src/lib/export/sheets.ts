// Ce vederi intră pe planșe: planurile nivelurilor, vederile fiecărei șarpante / structuri și
// elevațiile pereților, fermelor și grinzilor.
import { unit, type V3 } from "../structure/structure3d";
import type { Collected } from "./collect";
import type { Part, SheetGroup, ViewSpec } from "./types";

const X: V3 = [1, 0, 0], Y: V3 = [0, 1, 0], Z: V3 = [0, 0, 1];
/** Axonometrie izometrică, privită din față-dreapta-sus */
const ISO: [V3, V3] = [unit([1, 1, 0]), unit([-0.5, 0.5, Math.SQRT2])];
/** Înălțimea la care se taie planul unui nivel [m] */
const CUT = 1.0;

/** Direcția pe orizontală a celei mai lungi piese din grupă */
function along(parts: Part[], group?: RegExp): V3 | null {
  const c = parts.filter((p) => Math.hypot(p.x[0], p.x[1]) > 0.3 && (!group || group.test(p.group)));
  if (!c.length) return null;
  const p = c.reduce((a, b) => (b.length > a.length ? b : a));
  const u = unit([p.x[0], p.x[1], 0]);
  return u[0] < -1e-6 || (Math.abs(u[0]) < 1e-6 && u[1] < 0) ? [-u[0], -u[1], 0] : u;
}
const name = (s: Collected, count: number) => (count > 1 ? `${s.name} (${count} buc.)` : s.name);

/** `counts[id]` = bucățile fiecărei surse (0 = nu intră) */
export function sheetGroups(all: Collected[], count: (s: Collected) => number, o: { table: boolean; axo: boolean; pieces?: boolean }): SheetGroup[] {
  const on = all.filter((s) => s.parts.length && count(s) > 0);
  const out: SheetGroup[] = [];
  // desenul pieselor: la structuri, șarpante și ferme (pereții și planșeele au piese drepte, din tabel)
  const add = (title: string, views: ViewSpec[], pieces = false) => { if (views.length) out.push({ title, views, table: o.table, pieces: pieces && o.pieces !== false }); };
  const elevation = (s: Collected): ViewSpec => ({ title: name(s, count(s)), sources: [s.id], u: along(s.parts) ?? X, v: Z, dims: true });

  // nivelurile, de jos în sus: planul pereților și grinzilor, planșeul, elevațiile
  const levels = [...new Map(on.filter((s) => s.placed && s.storey && s.storey !== "Acoperiș").map((s) => [s.storey, s.elevation])).entries()].sort((a, b) => a[1] - b[1]);
  for (const [storey, z] of levels) {
    const here = on.filter((s) => s.placed && s.storey === storey);
    const walls = here.filter((s) => s.kind === "wall"), floors = here.filter((s) => s.kind === "floor"), beams = here.filter((s) => s.kind === "beam");
    // tabelul pereților vine după elevațiile lor
    if (walls.length) out.push({ title: `Plan pereți · ${storey}`, views: [{ title: `Secțiune la +${CUT.toLocaleString("ro-RO", { minimumFractionDigits: 2 })} m`, sources: walls.map((s) => s.id), u: X, v: Y, cut: z + CUT, dims: true }], table: false });
    add(`Elevații pereți · ${storey}`, walls.map(elevation));
    if (floors.length + beams.length) add(`Planșeu și grinzi peste ${storey}`, [{ title: "Vedere de sus", sources: [...floors, ...beams].map((s) => s.id), u: X, v: Y, dims: true }]);
  }

  for (const s of on) {
    if (s.kind !== "roof" && s.kind !== "structure") continue;
    const roof = s.kind === "roof";
    const ridge = roof ? along(s.parts, /^Coame|^Pane|^Cosoroabe/) : null;
    const views: ViewSpec[] = [{ title: "Vedere de sus", sources: [s.id], u: X, v: Y, dims: true }];
    if (ridge) {
      const side: V3 = Math.abs(ridge[0]) > 0.5 ? Y : X;
      views.push({ title: "Vedere pe deschidere", sources: [s.id], u: side, v: Z, dims: true }, { title: "Vedere în lung", sources: [s.id], u: ridge, v: Z, dims: true });
    } else views.push({ title: "Vedere din față (X–Z)", sources: [s.id], u: X, v: Z, dims: true }, { title: "Vedere laterală (Y–Z)", sources: [s.id], u: Y, v: Z, dims: true });
    if (o.axo) views.push({ title: "Axonometrie", sources: [s.id], u: ISO[0], v: ISO[1], dims: false });
    add(name(s, count(s)), views, true);
  }
  const trusses = on.filter((s) => s.kind === "truss");
  add("Ferme", trusses.map((s) => ({ ...elevation(s), u: along(s.parts, /tal|Tal/) ?? X })), true);
  const loose = on.filter((s) => !s.placed);
  add("Pereți", loose.filter((s) => s.kind === "wall").map(elevation));
  add("Planșee", loose.filter((s) => s.kind === "floor").map((s) => ({ title: name(s, count(s)), sources: [s.id], u: X, v: Y, dims: true })));
  add("Grinzi și căpriori", loose.filter((s) => s.kind === "beam").map(elevation));
  return out;
}
