// Căpriorul așezat pe pană (woodcalc-core::seat): crestătură în căprior și șuruburi de sus.
import { invoke } from "../invoke";
import { newJoint, type JointState } from "../project.svelte";
import { ETA_SCREWS, screwFromEta } from "./screwsEta";
import { barAxes, nodeV, structureInput, type StructureSpec, type V3 } from "../structure/structure3d";
import type { Action, CheckResult, Fastener, LoadDuration, SeismicSite, ServiceClass, SnowSite, WindSite } from "../types";

export type SeatPosition = "eave" | "over" | "top" | "ridge";
export const SEAT_POSITIONS: { id: SeatPosition; label: string }[] = [
  { id: "eave", label: "capătul de jos, pe pană sau cosoroabă" },
  { id: "over", label: "trece peste pană" },
  { id: "top", label: "capătul de sus, singur pe pană" },
  { id: "ridge", label: "la coamă, față în față cu perechea" },
];
export interface SeatMember { material: string; b: number; h: number }
export interface SeatSpec {
  position: SeatPosition;
  rafter: SeatMember;
  purlin: SeatMember;
  slope_deg: number;
  depth: number;
  fastener: Fastener;
  count: number;
  a2: number;
  tilt_deg: number;
  screw_u: number;
  tail: number;
  k_c90: number;
  service_class: ServiceClass;
  /** Două plăcuțe-ancoră pană-căprior, pentru ridicarea din vânt */
  anchor?: SeatAnchor | null;
}
export interface SeatAnchor { model: string; length: number; nails: number; f_nail_k: number; f_steel_k: number; eta: string }

const ANCHOR_ETA = "ETA-08/0186 din 20.06.2013";
/** Plăcuțe-ancoră pană-căprior (tablă S250GD de 2 mm, cuie cu profil 4,0×40): tabelul B.1 al
 *  agrementului, pentru două plăcuțe la o îmbinare. `nails` = cuiele unei plăcuțe, pe ambele piese. */
export const SEAT_ANCHORS: SeatAnchor[] = ([
  ["universală 170", 170, 6, 4.82, 10.1], ["stânga/dreapta 170", 170, 8, 5.24, 10.4],
  ["universală 210", 210, 10, 8.64, 10.1], ["stânga/dreapta 210", 210, 12, 9.56, 10.4],
  ["universală 250", 250, 14, 13.5, 10.1], ["stânga/dreapta 250", 250, 16, 15.0, 10.4],
] as [string, number, number, number, number][]).map(([model, length, nails, f_nail_k, f_steel_k]) => ({ model, length, nails, f_nail_k, f_steel_k, eta: ANCHOR_ETA }));
export interface SeatForces { fv: number; fh: number; fl: number; fh_mate: number; n: number; v1: number; v2: number; m: number }
export interface SeatCase extends SeatForces { name: string; duration: LoadDuration }
export interface SeatGeometry { seat: number; depth: number; h_ef: number; l_rafter: number; l_purlin: number; a3: number; edge_out: number; edge_in: number; tip_u: number; tip_z: number; rise: number }
export interface SeatCaseResult extends SeatForces { name: string; contact: number; lateral: number; axial: number; checks: CheckResult[]; max_utilization: number }
export interface SeatReport { geometry: SeatGeometry; layout: CheckResult[]; cases: SeatCaseResult[]; governing: number | null; max_utilization: number;
  /** Rigiditatea la lunecare a șuruburilor, Kser [kN/mm] */
  k_ser: number; notes: string[] }
export interface SeatForceSet { name: string; forces: SeatForces[] }
export interface SeatState {
  spec: SeatSpec;
  /** Valori caracteristice, pe acțiuni */
  forces: SeatForces[];
  /** Celelalte reazeme identice din structură */
  others: SeatForceSet[];
  direct: SeatCase[];
  actions?: Action[];
  names?: [string, string];
  notes?: string[];
}
export interface SeatPlace { node: number; normal: V3; turn: number; bars: number[]; frame?: boolean }
export interface SeatLoads { places: SeatPlace[]; forces: SeatForces[] }
export interface SeatGroup { key: string; names: [string, string]; input: { spec: SeatSpec; actions: Action[]; forces: SeatForces[] }; loads: SeatLoads[]; notes: string[] }

export const NO_FORCES: SeatForces = { fv: 0, fh: 0, fl: 0, fh_mate: 0, n: 0, v1: 0, v2: 0, m: 0 };

const seatInput = (s: SeatState, actions: Action[]) => ({
  spec: s.spec, actions: actions.map((a) => ({ ...a, exclusive_group: a.exclusive_group || null })), forces: s.forces, others: s.others, direct: s.direct,
});
export const analyzeSeat = (s: SeatState, actions: Action[]) => invoke<SeatReport>("analyze_seat", { input: seatInput(s, actions) });

export const structureSeats = (spec: StructureSpec, actions: Action[], snow: SnowSite | null, wind: WindSite | null, seismic: SeismicSite | null) =>
  invoke<SeatGroup[]>("structure3d_seats", { input: structureInput(spec, actions, snow, wind, seismic) });

/** Șuruburile încercate: de la cel mai subțire și scurt, fără găurire și apoi cu găuri pregătite */
function screwList(): Fastener[] {
  const out: Fastener[] = [];
  for (const d of [8, 10, 12])
    for (const predrilled of [false, true])
      for (const family of ["HBS", "TBS"]) {
        const sc = ETA_SCREWS.find((x) => x.family === family && x.d === d)!;
        for (let L = 160; L <= Math.min(500, sc.L[1]); L += 20) out.push({ ...screwFromEta(sc, L), predrilled });
      }
  return out;
}

/** Alege șurubul, adâncimea crestăturii și poziția pentru eforturile date */
export async function sizeSeat(s: SeatState, actions: Action[]): Promise<SeatSpec> {
  const first = await sizeScrews(s, actions);
  if (s.spec.anchor) return first;
  // dacă șuruburile nu duc singure și ridicarea din vânt, cea mai mică plăcuță-ancoră care ajută
  const check = (spec: SeatSpec) => analyzeSeat({ ...s, spec }, actions);
  const r = await check(first);
  if (r.max_utilization <= 1 || !r.cases.some((c) => c.fv < -1e-6)) return first;
  let best = { spec: first, u: r.max_utilization };
  for (const anchor of SEAT_ANCHORS) {
    const spec = await sizeScrews({ ...s, spec: { ...s.spec, anchor } }, actions);
    const u = (await check(spec)).max_utilization;
    if (u < best.u - 0.02) best = { spec, u };
    if (u <= 1) break;
  }
  return best.spec;
}

async function sizeScrews(s: SeatState, actions: Action[]): Promise<SeatSpec> {
  const list = screwList();
  const spec = await invoke<SeatSpec>("size_seat", { input: seatInput(s, actions), fasteners: list });
  const f = spec.fastener;
  // numele din catalog se pune la loc: calculul nu îl cunoaște
  spec.fastener = list.find((x) => x.d === f.d && x.length === f.length && x.head_d === f.head_d && x.predrilled === f.predrilled) ?? f;
  return spec;
}

/** Conturul căpriorului și al penei în planul lui vertical [mm]: u spre streașină, z de la fața de sus a penei */
export function seatShape(s: SeatSpec, g: SeatGeometry, L: number) {
  const a = (s.slope_deg * Math.PI) / 180, t = Math.tan(a), B = s.purlin.b / 2, toe = B - g.seat;
  const under = (u: number) => -t * (u - toe);
  const top = (u: number) => under(u) + s.rafter.h / Math.cos(a);
  const lo = s.position === "top" || s.position === "ridge" ? -s.tail : -L;
  const hi = s.position === "eave" ? s.tail : L;
  const rafter: [number, number][] = [[lo, top(lo)], [hi, top(hi)]];
  if (hi > B) rafter.push([hi, under(hi)], [B, under(B)], [B, 0]);
  else rafter.push([hi, 0]);
  rafter.push([toe, 0]);
  if (lo < toe - 0.5) rafter.push([lo, under(lo)]);
  const b = (s.tilt_deg * Math.PI) / 180;
  const head: [number, number] = [s.screw_u + g.l_rafter * Math.sin(b), g.l_rafter * Math.cos(b)];
  const tip: [number, number] = [g.tip_u, -g.tip_z];
  return { rafter, purlin: [[-B, 0], [B, 0], [B, -s.purlin.h], [-B, -s.purlin.h]] as [number, number][], head, tip, top, under };
}

/** Cât stă axa căpriorului peste axa penei [mm], perpendicular pe căprior */
export function seatRise(s: SeatSpec): number {
  const a = (s.slope_deg * Math.PI) / 180;
  const max = s.position === "ridge" ? s.purlin.b / 2 : s.purlin.b;
  const seat = Math.sin(a) * max <= s.depth ? max : s.depth / Math.sin(a);
  return (s.purlin.h / 2) * Math.cos(a) + (s.purlin.b / 2 - seat) * Math.sin(a) + s.rafter.h / 2;
}

/**
 * Căpriorii desenați cu axa prin axa penei se ridică la locul lor, pe pană (doar în desen: axele de
 * calcul rămân în noduri). Cei din dreptul cadrelor, din aceeași grupă și cu aceeași pantă, se ridică
 * la fel, ca acoperișul să rămână plan. Cei cu excentricitate pusă de tine rămân cum sunt. Întoarce
 * câți s-au mutat.
 */
export function raiseRafters(spec: StructureSpec, groups: SeatGroup[]): number {
  const axes = spec.bars.map((b) => barAxes(nodeV(spec.nodes[b.i]), nodeV(spec.nodes[b.j]), b.roll_deg));
  const kind = (k: number) => `${spec.bars[k].section} ${Math.round(Math.asin(Math.min(1, Math.abs(axes[k][0][2]))) * 180 / Math.PI)}`;
  const rise = new Map<string, number>();
  // întâi reazemele de jos: la coamă diferența e de milimetri
  const order = [...groups].sort((a, b) => Number(b.input.spec.position === "eave") - Number(a.input.spec.position === "eave"));
  for (const g of order) {
    // toate piesele legate deasupra penei urcă la fel, pe verticală
    const up = seatRise(g.input.spec) / Math.cos((g.input.spec.slope_deg * Math.PI) / 180);
    for (const k of g.loads.flatMap((l) => l.places.flatMap((x) => x.bars)))
      if (!rise.has(kind(k))) rise.set(kind(k), Math.round(up * Math.hypot(axes[k][0][0], axes[k][0][1])));
  }
  let n = 0;
  spec.bars.forEach((b, k) => {
    const e = rise.get(kind(k));
    if (!e || b.ecc) return;
    // „în sus” în axele barei, oricum ar fi rotită
    const y = axes[k][1][2], z = axes[k][2][2];
    b.ecc = Math.abs(z) >= Math.abs(y) ? { y: 0, z: e * Math.sign(z), calc: false } : { y: e * Math.sign(y), z: 0, calc: false };
    n++;
  });
  // jugurile golurilor urcă odată cu căpriorii tăiați de pe ele
  for (const b of spec.bars) {
    if (!b.opn || b.ecc) continue;
    const near = spec.bars.find((x) => x.ecc && x !== b && [x.i, x.j].some((q) => q === b.i || q === b.j));
    const e = Math.max(Math.abs(near?.ecc?.y ?? 0), Math.abs(near?.ecc?.z ?? 0));
    if (e) b.ecc = { y: 0, z: e, calc: false };
  }
  return n;
}

/** Descrierea scurtă, pentru subtitlu și liste */
export function seatText(s: SeatSpec): string {
  const width = s.position === "ridge" ? s.purlin.b / 2 : s.purlin.b;
  const depth = Math.round(Math.min(s.depth, width * Math.sin((s.slope_deg * Math.PI) / 180)));
  return `${depth ? `crestătură ${depth} mm` : "fără crestătură"} · ${s.count} × ${s.fastener.eta_screw?.split(" · ")[0] ?? `șurub Ø${s.fastener.d}`} × ${s.fastener.length}${s.fastener.predrilled ? ", cu gaură pregătită" : ""}${s.anchor ? ` · 2 plăcuțe-ancoră ${s.anchor.model}` : ""}`;
}

export function newSeat(name: string): JointState {
  const j = newJoint(name);
  j.seat = {
    spec: {
      position: "eave", rafter: { material: "C24", b: 80, h: 160 }, purlin: { material: "C24", b: 120, h: 200 }, slope_deg: 30, depth: 30,
      fastener: screwFromEta(ETA_SCREWS.find((x) => x.family === "HBS" && x.d === 8)!, 280), count: 1, a2: 96, tilt_deg: 0, screw_u: 0, tail: 160, k_c90: 1, service_class: "SC2",
    },
    forces: [], others: [], direct: [{ ...NO_FORCES, name: "Ipoteza 1", duration: "short_term", fv: 4, fh: 0.5 }], names: ["Căprior", "Pană"],
  };
  j.mode = "direct";
  return j;
}
