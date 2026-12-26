// Alcătuirea plăcii metalice a unui nod: în mijloc (fantă) sau pe fețele pieselor, plăcuță
// perforată din catalog sau placă croită, prinsă cu cuie, șuruburi, buloane sau dornuri. La
// schimbarea alcătuirii tijele se propun din nou, după secțiunile pieselor.
import { orElse } from "../invoke";
import type { FastenerGroup, NodeMember, NodePlate, NodeSpec, PerforatedPlate, PlatePosition } from "./nodes";
import { ETA_SCREWS, screwFromEta } from "../joints/screwsEta";
import { defaultFastener, type Fastener, type FastenerKind } from "../types";
import { clamp } from "../util";

export type PlatePlace = "slot" | "both" | "one";
export type PlateFix = "nail" | "screw" | "bolt" | "dowel";
export interface PlateSetup { place: PlatePlace; perforated: boolean; fix: PlateFix }

export const PLATE_PLACES: { id: PlatePlace; label: string }[] = [
  { id: "both", label: "Pe ambele fețe" },
  { id: "one", label: "Pe o față" },
  { id: "slot", label: "În mijloc (fantă)" },
];
export const PLATE_FIXES: { id: PlateFix; label: string }[] = [
  { id: "nail", label: "Cuie" },
  { id: "screw", label: "Șuruburi" },
  { id: "bolt", label: "Buloane / tije filetate" },
  { id: "dowel", label: "Dornuri" },
];
/** De ce nu merge o prindere cu poziția și tipul plăcii (null = merge) */
export function fixProblem(s: Pick<PlateSetup, "place" | "perforated">, fix: PlateFix): string | null {
  const small = fix === "nail" || fix === "screw";
  if (s.place === "slot" && small) return "Placa din fantă se prinde cu tije care trec prin toată piesa";
  if (s.place !== "slot" && fix === "dowel") return "Dornurile nu au cap: nu țin o placă pe fața piesei";
  if (s.perforated && !small) return "Găurile Ø5 ale plăcuțelor perforate sunt pentru cuie Ø4 și șuruburi Ø5";
  return null;
}

/** Plăcuțe perforate Rothoblaas LBV (oțel S250GD, găuri Ø5 la 20 mm, decalate), din fișa produsului */
export interface CatalogPlate { model: string; width: number; length: number; t: number }
const lbv = (t: number, list: [number, number[]][]): CatalogPlate[] =>
  list.flatMap(([w, ls]) => ls.map((l) => ({ model: `LBV ${w}×${l}×${String(t).replace(".", ",")}`, width: w, length: l, t })));
export const LBV_PLATES: CatalogPlate[] = [
  ...lbv(2, [[40, [120, 160]], [60, [140, 200, 240]], [80, [200, 240, 300]], [100, [140, 200, 240, 300, 400, 500]], [120, [200, 240, 300]], [140, [400]], [160, [400]], [200, [300]]]),
  ...lbv(1.5, [[60, [600, 800]], [80, [600, 800]], [100, [800, 1000]]]),
];
/** Lățimile foilor de 1200 mm (2 mm), care se taie la lungime */
export const LBV_STRIPS = [40, 60, 80, 100, 120, 140, 160, 180, 200, 220, 240, 260, 280, 300, 400];
/** Placă tăiată la lungime din foaia de 1200 mm */
export function cutPlate(width: number, length: number): CatalogPlate {
  const l = Math.min(1200, Math.max(40, Math.round(length / 20) * 20 || 40));
  return { model: `LBV ${width}×${l}×2 (din 1200)`, width, length: l, t: 2 };
}
export const LBV_STEEL = { label: "S250GD", f_y: 250, f_u: 330 };
export const holeCount = (p: { width: number; length: number }) => Math.floor(p.width / 20) * Math.floor(p.length / 20);

export function setupOf(spec: NodeSpec): PlateSetup | null {
  const pl = spec.plate;
  if (!pl) return null;
  const k = plateGroups(spec)[0]?.fastener.kind ?? "bolt";
  return {
    place: pl.position === "slot" ? "slot" : pl.position === "outer_one" ? "one" : "both",
    perforated: !!pl.perforated,
    fix: k === "bolt" ? "bolt" : k === "dowel" ? "dowel" : k === "screw" ? "screw" : "nail",
  };
}
export const plateGroups = (spec: NodeSpec): FastenerGroup[] =>
  spec.members.flatMap((m) => [m.group, ...(m.extra_groups ?? [])]).filter((g): g is FastenerGroup => g?.link.kind === "plate");

/** Cea mai apropiată alcătuire care se poate executa */
export function fixSetup(s: PlateSetup): PlateSetup {
  const out = { ...s, perforated: s.perforated && s.place !== "slot" };
  if (fixProblem(out, out.fix)) out.fix = out.place === "slot" ? "dowel" : out.perforated ? "nail" : "bolt";
  return out;
}

const floor10 = (x: number) => Math.floor(x / 10) * 10;

function proposeFastener(s: PlateSetup, b: number, t: number): Fastener {
  // din ambele fețe: vârfurile nu trebuie să se întâlnească la mijlocul piesei
  const room = s.place === "both" ? b / 2 : b - 10;
  if (s.fix === "nail") return { ...defaultFastener("nail_ring"), d: 4, length: clamp(floor10(room + t), 40, 60) };
  if (s.fix === "screw") {
    const L = floor10(room + t);
    if (s.perforated) {
      const lbs = ETA_SCREWS.find((x) => x.id === "LBS Ø5");
      if (lbs) return screwFromEta(lbs, clamp(L, 40, 60));
    }
    const length = clamp(L, 50, 160);
    return { ...defaultFastener("screw"), d: 8, length, thread_length: Math.min(100, length - 10) };
  }
  const kind: FastenerKind = s.fix;
  return { ...defaultFastener(kind), d: b >= 140 ? 16 : 12 };
}

/** Rânduri, tije pe rând și distanțe peste minimele EC5 (cuie d < 5, ρk ≤ 420; buloane Tabel 8.4) */
function proposeLayout(f: Fastener, h: number): Pick<FastenerGroup, "rows" | "per_row" | "a1" | "a2" | "a3"> {
  const d = f.d;
  const small = f.kind.startsWith("nail");
  const up = (x: number) => Math.ceil(x / 5) * 5;
  const [a1, a2, a3, a4] = small ? [10 * d, 5 * d, 15 * d, 7 * d] : f.kind === "screw" ? [12 * d * 0.7, 5 * d, 15 * d, 7 * d] : [7 * d, 4 * d, Math.max(7 * d, 80), 4 * d];
  const fit = Math.floor((h - 2 * a4) / up(a2)) + 1;
  return { rows: clamp(fit, 1, small ? 5 : 2), per_row: small ? 4 : 2, a1: up(a1), a2: up(a2), a3: up(a3 + 5) };
}

/** Plăcuța din catalog potrivită: cât mai lată, dar nu mai lată decât piesele, și destul de lungă */
export function suggestPlate(spec: NodeSpec): CatalogPlate {
  const ms = spec.members.filter((m) => m.group);
  const h = Math.min(...(ms.length ? ms : spec.members).map((m) => m.h));
  const reach = Math.max(0, ...ms.filter((m) => !m.continuous).map((m) => m.end));
  const need = Math.max(240, 2 * 60 + reach + 80);
  const list = LBV_PLATES.filter((p) => p.t === 2 && p.width <= Math.max(40, h - 20));
  const long = list.filter((p) => p.length >= need).sort((a, b) => b.width - a.width || a.length - b.length);
  return long[0] ?? [...list].sort((a, b) => b.length - a.length || b.width - a.width)[0] ?? LBV_PLATES[0];
}

export function setCatalogPlate(pl: NodePlate, c: CatalogPlate) {
  const keep: Partial<PerforatedPlate> = pl.perforated ?? {};
  pl.t = c.t;
  pl.f_y = LBV_STEEL.f_y;
  pl.f_u = LBV_STEEL.f_u;
  pl.outline = [];
  pl.perforated = {
    hole_d: 5, auto_place: true, cx: 0, cy: 0, angle_deg: 0, a3_min: 0, a4_min: 0, all_holes: false,
    ...keep, model: c.model, width: c.width, length: c.length,
  };
}

/** Trece: ca la `utilClass`, 100% exact e bun (calculul plastic se oprește fix la 1) */
export const passes = (u: number) => u <= 1 + 1e-9;

/** Caută cea mai mică plăcuță (după arie) care ține eforturile. `quick` dă utilizarea din calculul
 *  plan, cu placa rigidă; cele care trec sunt verificate cu `full`, calculul afișat al nodului.
 *  Dacă niciuna nu trece, rămâne cea mai puțin depășită. */
export async function fitPlate(spec: NodeSpec, quick: (s: NodeSpec) => Promise<number>, full: (s: NodeSpec) => Promise<number>, maxFull = 8): Promise<{ model: string; utilization: number }> {
  const h = Math.max(...spec.members.map((m) => m.h));
  const cuts = LBV_STRIPS.filter((w) => w >= 80).flatMap((w) => [300, 400, 500, 600, 800].map((l) => cutPlate(w, l)));
  const list = [...LBV_PLATES.filter((p) => p.t === 2), ...cuts]
    .filter((p) => p.width <= h)
    .filter((p, i, all) => all.findIndex((q) => q.width === p.width && q.length === p.length) === i)
    .sort((a, b) => a.width * a.length - b.width * b.length);
  const withPlate = (p: CatalogPlate, fe: boolean) => {
    const s: NodeSpec = structuredClone(spec);
    setCatalogPlate(s.plate!, p);
    s.plate!.fe = fe;
    return s;
  };
  let best = { p: undefined as CatalogPlate | undefined, u: Infinity };
  const quickAll = (ps: CatalogPlate[]) => Promise.all(ps.map((p) => quick(withPlate(p, false)).catch(orElse(Infinity))));
  // cele mai mari plăcuțe întâi: dacă nici ele nu țin, restul nu mai are rost
  const big = list.slice(-8);
  const bigU = await quickAll(big);
  if (!bigU.some(passes)) {
    const k = bigU.indexOf(Math.min(...bigU));
    if (Number.isFinite(bigU[k])) setCatalogPlate(spec.plate!, big[k]);
    return { model: spec.plate!.perforated!.model, utilization: bigU[k] ?? Infinity };
  }
  let checked = 0;
  // cel mult `maxFull` calcule complete, ca să nu dureze la nodurile care nu se pot rezolva
  for (let i = 0; i < list.length && !passes(best.u) && checked < maxFull; i += 4) {
    const batch = list.slice(i, i + 4);
    const us = await quickAll(batch);
    for (let k = 0; k < batch.length && !passes(best.u) && checked < maxFull; k++) {
      if (!passes(us[k])) continue;
      checked++;
      const u = await full(withPlate(batch[k], spec.plate!.fe ?? true)).catch(orElse(Infinity));
      if (u < best.u) best = { p: batch[k], u };
    }
  }
  if (!best.p) return { model: spec.plate!.perforated!.model, utilization: Infinity };
  setCatalogPlate(spec.plate!, best.p);
  return { model: best.p.model, utilization: best.u };
}

const positionOf = (s: PlateSetup): PlatePosition =>
  s.place === "slot" ? "slot" : s.place === "one" ? "outer_one" : s.fix === "bolt" ? "outer_both" : "both_faces_single";

/** Pune alcătuirea pe nod: poziția și grosimea plăcii, tijele propuse pe fiecare piesă. */
export function applySetup(spec: NodeSpec, wanted: PlateSetup) {
  const s = fixSetup(wanted);
  const fresh = !spec.plate;
  const old = spec.plate ? setupOf(spec) : null;
  const pl: NodePlate = (spec.plate ??= { position: "slot", t: 8, f_y: 235, f_u: 360, outline: [], margin: 0, fe: true, mesh: 0 });
  pl.position = positionOf(s);
  const group = (m: NodeMember): FastenerGroup => ({
    fastener: defaultFastener("bolt"), link: { kind: "plate" }, rows: 1, per_row: 1, a1: 0, a2: 0, a3: 0, offset: 0, ...(m.group ?? {}),
  });
  // un nod lemn pe lemn care primește placă: toate piesele se prind de ea
  if (fresh) for (const m of spec.members) m.group = { ...group(m), link: { kind: "plate" }, offset: 0 };
  const bmin = Math.min(...spec.members.map((m) => m.b));
  if (s.perforated) {
    if (!pl.perforated) setCatalogPlate(pl, suggestPlate(spec));
  } else {
    if (pl.perforated || fresh) { pl.f_y = 235; pl.f_u = 360; pl.outline = []; }
    pl.perforated = null;
    // aceeași prindere mutată de pe o față pe ambele: grosimea aleasă rămâne
    if (fresh || old?.perforated || old?.fix !== s.fix) pl.t = s.fix === "nail" ? 3 : s.fix === "screw" ? 5 : bmin >= 140 ? 10 : 8;
  }
  for (const m of spec.members) {
    const kept = (m.extra_groups ?? []).filter((g) => g.link.kind !== "plate");
    if (m.extra_groups) m.extra_groups = kept;
    if (m.group?.link.kind !== "plate") continue;
    const f = proposeFastener(s, m.b, pl.t);
    const lay = proposeLayout(f, m.h);
    m.group = { ...m.group, fastener: f, plate_position: null, offset: 0, ...lay, a3: m.continuous ? 0 : lay.a3 };
  }
}

/** Descrierea scurtă a plăcii (titluri, breviar) */
export function plateText(pl: NodePlate): string {
  const pos = pl.position === "slot" ? "în fantă" : pl.position === "outer_one" ? "pe o față" : "pe ambele fețe";
  const kind = pl.perforated ? `plăcuță perforată ${pl.perforated.model.replace(" (din 1200)", "")} (${holeCount(pl.perforated)} găuri Ø${pl.perforated.hole_d})` : `placă ${pl.t} mm`;
  return `${kind} ${pos}`;
}
