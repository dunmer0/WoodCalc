// Toate elementele proiectului ca surse de export: piese la locul lor (clădirea din plan, sau puse
// alături când nu sunt în plan), plăci și feronerie. De aici ies extrasul, planșele și IFC-ul.
import { invoke, orElse } from "../invoke";
import { analyzeRoof, analyzeTruss, analyzeWall } from "../api";
import { analyzePlanSteelBeam, beamName, elementOf, steelProfiles, topLevel, wallLength, type PlanBeam, type SteelProfile } from "../building/building";
import { roofFrame, structureFromBuilding, trussStructure } from "../building/buildingStructure";
import { seismicSite, wallAnalysisInput, type ElementState, type FloorState, type Project, type RoofState, type TrussState, type WallState } from "../project.svelte";
import { settings } from "../report/settings.svelte";
import { add, newStructure, scale, structureFromRoof, type StructureSpec, type V3 } from "../structure/structure3d";
import { pieces } from "../structure/cuts";
import type { RoofSpec, TrussLayout } from "../types";
import { fastenerHw, jointHardware, packHardware, roofHardware, trussHardware } from "./hardware";
import { hasShell, wallFrame } from "../structure/structureShell";
import { stepNotchesOf } from "../structure/notches";
import { addFeatures } from "./features";
import { prism, structureParts } from "./parts";
import { panelRoofParts, roofParts, structurePlates } from "./roofs";
import type { ExportModel, ExportOptions, Info, Part, Source, SourceKind } from "./types";
import { floorParts, wallParts, type Frame } from "./walls";
import { projectActions, snap } from "../util";

const actionsOf = projectActions;

/** O sursă cu numărul propus de bucăți; `placed` = are locul ei în clădire, `group` = structura 3D din care face parte (se mută împreună) */
export interface Collected extends Source { proposed: number; placed: boolean; group?: string; error?: string }

const inShell = (z: number) => `Structuri 3D +${z.toLocaleString("ro-RO", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
/** Peretele sau panoul desenat într-o structură 3D */
function shellOf<K extends "walls" | "decks">(p: Project, list: K, structure: string | undefined, id: string) {
  const s = structure ? p.structures?.find((x) => x.id === structure)?.spec : null;
  return (s?.[list] as { wall?: string; ref?: string }[] | undefined)?.find((x) => (x.wall ?? x.ref) === id) as NonNullable<StructureSpec[K]>[number] | undefined;
}

const LOCAL: Frame = { o: [0, 0, 0], ux: [1, 0, 0], uy: [0, 1, 0] };
const UP: V3 = [0, 0, 1];

function source(id: string, kind: SourceKind, name: string, over: Partial<Collected> = {}): Collected {
  return { id, kind, name, count: 1, proposed: 1, placed: false, storey: "", elevation: 0, parts: [], panels: [], hardware: [], notes: [], ...over };
}

/** Barele de oțel ale unei structuri 3D: câte o poziție pe profil și lungime, cu masa din catalog */
function steelBars(s: StructureSpec, profiles: SteelProfile[]): Source["hardware"] {
  const rows = new Map<string, { name: string; count: number; mass: number | null }>();
  for (const pc of pieces(s)) {
    const st = s.sections[s.bars[pc.bars[0]].section]?.steel;
    if (!st) continue;
    const L = Math.ceil(pc.length * 100 - 1e-6) / 100;
    const kg = profiles.find((x) => x[0] === st.profile)?.[3] ?? null;
    const name = `Profil ${st.profile} ${st.grade}, L = ${L.toLocaleString("ro-RO", { minimumFractionDigits: 2, maximumFractionDigits: 2 })} m`;
    const r = rows.get(name) ?? { name, count: 0, mass: kg === null ? null : kg * L };
    r.count++;
    rows.set(name, r);
  }
  return [...rows.values()].map((r) => ({ kind: "connector" as const, name: r.name, count: r.count, mass: r.mass, place: s.name }));
}

function structureSources(p: Project, profiles: SteelProfile[]): Promise<Collected[]> {
  const tl = topLevel(p);
  return Promise.all((p.structures ?? []).map(async (st) => {
    const s = snap(st.spec);
    const placed = !!s.source?.building || p.building?.roof?.id === st.id || !!s.wall_links?.length;
    const out = source(st.id, "structure", s.name, { placed, ...(hasShell(s) ? { group: st.id } : {}) });
    if (placed && tl) Object.assign(out, { storey: "Acoperiș", elevation: tl.elevation + tl.height });
    // pragurile chertate din îmbinări: ciocul la capătul piesei, locașul în piesa în care intră
    const notches = await stepNotchesOf(s, p.joints, st.id).catch(orElse([]));
    out.parts = structureParts(s, notches);
    // găurile și crestăturile din îmbinările structurii; fără ele piesele rămân simple
    await addFeatures(out.parts, s, p.joints, st.id, notches).catch(orElse(undefined));
    out.hardware = [...packHardware(s), ...steelBars(s, profiles)];
    if (s.sections.some((g) => g.steel)) out.notes.push("barele de oțel sunt în extras la feronerie; nu apar în planșe și în IFC");
    const roof = s.source?.kind === "roof" ? p.roofs.find((r) => r.id === s.source!.id)?.roof : null;
    if (roof) {
      const plates = structurePlates(snap(roof), s);
      out.parts.push(...plates);
      out.notes.push(`piesele și lungimile sunt din Model 3D${plates.length ? "; cosoroabele sunt adăugate din datele șarpantei" : ""}`);
      if ((roof.hip || roof.outline || roof.valley) && roof.geometry.overhang > 0.01) out.notes.push("modelul 3D se oprește la axa pereților: streașina nu e în lungimea căpriorilor");
    }
    return out;
  }));
}

async function roofSource(p: Project, rs: RoofState): Promise<Collected> {
  const roof: RoofSpec = snap(rs.roof), actions = actionsOf(p), snow = snap(p.snow), wind = snap(p.wind);
  const rf = p.building?.roof, tl = topLevel(p);
  const onBuilding = !!tl && rf?.kind === "roof" && rf.id === rs.id;
  const linked = (p.structures ?? []).some((s) => s.spec.source?.kind === "roof" && s.spec.source.id === rs.id) || (rf?.kind === "structure" && rf.from === rs.id);
  const out = source(rs.id, "roof", roof.name, { placed: onBuilding, count: linked ? 0 : 1, proposed: linked ? 0 : 1 });
  const sd = shellOf(p, "decks", rs.structure, rs.id);
  if (sd) Object.assign(out, { storey: inShell(sd.z), elevation: sd.z, group: rs.structure });
  if (onBuilding) Object.assign(out, { storey: "Acoperiș", elevation: tl.elevation + tl.height });
  if (linked) out.notes.push("are structură 3D, care intră în locul ei; pune 1 aici și 0 acolo dacă vrei piesele din datele șarpantei");
  const spec = snap(roof);
  if (spec.geometry.purlin_x === null || !spec.geometry.ridge_purlin) spec.geometry.rafter_joint = { kind: "continuous" };
  const a = await analyzeRoof(spec, actions, snow, wind, seismicSite(p)).catch(orElse(null));
  let r;
  if (!a) out.notes.push("șarpanta nu s-a putut calcula: feroneria ei lipsește din extras");
  if (roof.panel) {
    if (!a) throw new Error("Panourile de acoperiș nu s-au putut calcula; verifică datele șarpantei.");
    let f = LOCAL;
    if (sd) {
      const u = sd.span_x ? sd.a[1] : sd.a[0], v = sd.span_x ? sd.a[0] : sd.a[1];
      f = sd.span_x ? { o: [v, u, sd.z], ux: [0, 1, 0], uy: [1, 0, 0] } : { o: [u, v, sd.z], ux: [1, 0, 0], uy: [0, 1, 0] };
    } else if (onBuilding) {
      const q = roofFrame(p, { ridge_x: rf!.ridge_x });
      const u = (q.u0 + q.u1 - a.layout.purlin_length) / 2, v = (q.v0 + q.v1 - roof.geometry.span) / 2;
      f = rf!.ridge_x ? { o: [u, v, q.zt], ux: [1, 0, 0], uy: [0, 1, 0] } : { o: [v, u, q.zt], ux: [0, 1, 0], uy: [1, 0, 0] };
    }
    r = panelRoofParts(roof, a, f);
  } else {
    // cleștele prins în montanți nu are model 3D: piesele șarpantei sunt aceleași
    const plain = { ...roof, collar_wall: null };
    let s: StructureSpec;
    if (onBuilding) s = (await structureFromBuilding({ ...p, roofs: p.roofs.map((x) => (x.id === rs.id ? { ...x, roof: plain } : x)) }, { kind: "roof", id: rs.id, ridge_x: rf!.ridge_x })).st.spec;
    else {
      s = newStructure(roof.name, "free").spec;
      await structureFromRoof(s, plain, actions, snow, wind);
    }
    r = roofParts(roof, s);
  }
  out.parts = r.parts;
  out.notes.push(...r.notes);
  if (a) out.hardware = roofHardware(spec, a, r.rafters, r.pairs, r.collars, r.parts.filter((x) => x.group === "Cosoroabe").map((x) => x.length));
  if (roof.panel?.girder) {
    const g = roof.panel.girder, n = r.parts.filter((x) => x.group === "Traverse").length;
    out.hardware.push(fastenerHw(g.fastener, 2 * g.count * n, "traversele panourilor"));
  }
  return out;
}

/** Doar barele fermelor din modelul spațial (fără legături și contravântuiri); `first` = o singură fermă */
function trussOnly(s: StructureSpec, first: boolean): StructureSpec {
  const keep = first ? /^F1 / : /^F\d+ /;
  return { ...s, bars: s.bars.filter((b) => keep.test(b.name)) };
}

async function trussSource(p: Project, ts: TrussState): Promise<Collected> {
  const t = snap(ts.truss), rf = p.building?.roof, tl = topLevel(p), actions = actionsOf(p);
  const onBuilding = !!tl && rf?.kind === "truss" && rf.id === ts.id;
  const linked = (p.structures ?? []).some((s) => s.spec.source?.kind === "truss" && s.spec.source.id === ts.id) || (rf?.kind === "structure" && rf.from === ts.id);
  const out = source(ts.id, "truss", t.name, { placed: onBuilding, count: linked ? 0 : 1, proposed: linked ? 0 : 1 });
  const a = await analyzeTruss(t, actions, snap(p.snow), snap(p.wind), seismicSite(p)).catch(orElse(null));
  let n = 1;
  if (onBuilding) {
    const s = (await structureFromBuilding(p, { kind: "truss", id: ts.id, ridge_x: rf!.ridge_x })).st.spec;
    out.parts = structureParts(trussOnly(s, false));
    n = new Set(s.bars.map((b) => b.name.match(/^F(\d+) /)?.[1]).filter(Boolean)).size;
    Object.assign(out, { storey: "Acoperiș", elevation: tl.elevation + tl.height });
    out.notes.push(`${n} ferme pe lungimea clădirii; legăturile dintre ferme nu sunt incluse`);
  } else {
    const lay = await invoke<TrussLayout>("truss_layout", { truss: t.truss });
    out.parts = structureParts(trussOnly(trussStructure(ts, lay, actions, null).st.spec, true));
    if (!linked) out.notes.push("o fermă: pune numărul de ferme la „bucăți”; legăturile dintre ele nu sunt incluse");
  }
  if (linked) out.notes.push("are structură 3D, care intră în locul ei");
  for (const q of out.parts) q.name = q.name.replace(/^F(\d+) (.*)$/, onBuilding ? "$2 · F$1" : "$2");
  if (!t.joints?.enabled) out.notes.push("îmbinările fermei nu sunt calculate: plăcile și tijele din noduri lipsesc din extras");
  if (a) out.hardware = trussHardware(t, a).map((h) => ({ ...h, count: h.count * n }));
  return out;
}

async function wallSource(p: Project, ws: WallState): Promise<Collected> {
  const pw = p.building?.walls.find((w) => w.wall === ws.id);
  const l = pw && p.building!.levels.find((x) => x.id === pw.level);
  const out = source(ws.id, "wall", ws.wall.name, { placed: !!l, storey: l?.name ?? "", elevation: l?.elevation ?? 0 });
  let f = LOCAL;
  if (pw && l) {
    const L = wallLength(pw) || 1, ux: V3 = [(pw.b.x - pw.a.x) / L, (pw.b.y - pw.a.y) / L, 0];
    f = { o: [pw.a.x, pw.a.y, l.elevation], ux, uy: [-ux[1], ux[0], 0] };
  }
  const sw = shellOf(p, "walls", ws.structure, ws.id);
  if (sw) {
    f = wallFrame(sw);
    Object.assign(out, { storey: inShell(sw.z), elevation: sw.z, group: ws.structure });
  }
  const w = snap(ws);
  const an = w.wall.racking.enabled && !w.wall.racking.bracing ? await analyzeWall(wallAnalysisInput(p, ws)).catch(orElse(null)) : null;
  const { straps: _, ...built } = wallParts(w, f, an);
  return Object.assign(out, built);
}

function floorSource(p: Project, fs: FloorState): Collected {
  const pf = p.building?.floors?.find((f) => f.floor === fs.id);
  const l = pf && p.building!.levels.find((x) => x.id === pf.level);
  const out = source(fs.id, "floor", fs.floor.name, { placed: !!l, storey: l?.name ?? "", elevation: l?.elevation ?? 0 });
  const sd = shellOf(p, "decks", fs.structure, fs.id);
  const at = sd ? { a: { x: sd.a[0], y: sd.a[1] }, b: { x: sd.b[0], y: sd.b[1] }, span_x: sd.span_x, z: sd.z } : pf && l ? { ...pf, z: l.elevation + l.height } : null;
  if (sd) Object.assign(out, { storey: inShell(sd.z), elevation: sd.z, group: fs.structure });
  if (at) {
    const x0 = Math.min(at.a.x, at.b.x), y0 = Math.min(at.a.y, at.b.y), dx = Math.abs(at.b.x - at.a.x), dy = Math.abs(at.b.y - at.a.y);
    const f: Frame = { o: [x0, y0, at.z], ux: at.span_x ? [1, 0, 0] : [0, 1, 0], uy: at.span_x ? [0, 1, 0] : [1, 0, 0] };
    // planșeul prins pe fața peretelui are fața de sus la cota peretelui
    if (p.walls.some((w) => w.floor?.id === fs.id && w.floor.on_face)) {
      const fl = fs.floor;
      f.o[2] -= fl.kind === "panel" && fl.girder ? fl.girder.thickness / 1000 : fl.joist.section.h / 1000;
    }
    return Object.assign(out, floorParts(snap(fs), f, at.span_x ? dx : dy, at.span_x ? dy : dx));
  }
  const given = fs.seismic_width ?? fs.floor.vibration?.width ?? null;
  const r = floorParts(snap(fs), LOCAL, fs.floor.spans.reduce((a, b) => a + b, 0), given ?? 4);
  if (!given) r.notes.push("planșeul nu e în plan și nu are lățime: s-au luat 4 m");
  return Object.assign(out, r);
}

/** Grindă / căprior individual, cu panta lui, sau grinda din plan */
function beamSource(p: Project, el: ElementState, pb?: PlanBeam): Collected {
  const b = snap(el.beam), l = pb && p.building!.levels.find((x) => x.id === pb.level);
  const out = source(pb?.id ?? el.id, "beam", b.name, { placed: !!l, storey: l?.name ?? "", elevation: l?.elevation ?? 0 });
  const h = b.member.section.h / 1000;
  if (pb && l) {
    const z = l.elevation + l.height - h / 2;
    out.parts = [prism(b.name, "Grinzi", b.member, [pb.a.x, pb.a.y, z], [pb.b.x, pb.b.y, z], UP)];
    return out;
  }
  const L = b.beam.spans.reduce((a, x) => a + x, 0) + (b.beam.cantilever_left ?? 0) + (b.beam.cantilever_right ?? 0);
  if (L > 0) out.parts = [prism(b.name, b.beam.slope_deg ? "Căpriori" : "Grinzi", b.member, [0, 0, 0], [L, 0, L * Math.tan((b.beam.slope_deg * Math.PI) / 180)], UP)];
  if (el.mode === "direct") out.notes.push("elementul are eforturi directe: lungimea e cea din schema lui statică");
  return out;
}

async function steelBeam(p: Project, pb: PlanBeam): Promise<Collected> {
  const s = pb.steel!, l = p.building!.levels.find((x) => x.id === pb.level);
  const out = source(pb.id, "beam", beamName(p, pb), { placed: true, storey: l?.name ?? "", elevation: l?.elevation ?? 0 });
  const L = Math.hypot(pb.b.x - pb.a.x, pb.b.y - pb.a.y);
  const { b: _b, h: _h, lastUtil: _u, ...beam } = snap(s);
  const kg = await analyzePlanSteelBeam({ beam: { ...beam, loads: [] }, walls: [], floors: [], actions: actionsOf(p) }).then((r) => r.analysis.profile.mass, () => null);
  out.hardware = [{ kind: "connector", name: `Profil ${s.profile} ${s.grade}, L = ${L.toLocaleString("ro-RO", { minimumFractionDigits: 2, maximumFractionDigits: 2 })} m`, count: 1, mass: kg === null ? null : kg * L, place: out.name }];
  out.notes.push("grinda metalică e în extras la feronerie; nu apare în planșe și în IFC");
  return out;
}

function bbox(parts: Part[]) {
  const lo: V3 = [Infinity, Infinity, Infinity], hi: V3 = [-Infinity, -Infinity, -Infinity];
  for (const q of parts) for (const c of [q.o, add(q.o, scale(q.x, q.length))]) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], c[k]); hi[k] = Math.max(hi[k], c[k]); }
  return { lo, hi };
}

/** Elementele fără loc în clădire se pun unul lângă altul, în dreapta clădirii, să nu se suprapună în IFC */
function layAside(all: Collected[]) {
  const fixed = bbox(all.filter((s) => s.placed).flatMap((s) => s.parts));
  let x = Number.isFinite(fixed.hi[0]) ? fixed.hi[0] + 3 : 0;
  const y0 = Number.isFinite(fixed.lo[1]) ? fixed.lo[1] : 0;
  const done = new Set<Collected>();
  for (const s of all) {
    if (s.placed || done.has(s)) continue;
    // pereții și panourile unei structuri 3D rămân la locul lor față de barele ei
    const group = s.group ? all.filter((x) => x.group === s.group && !x.placed) : [s];
    group.forEach((x) => done.add(x));
    const parts = group.flatMap((x) => x.parts);
    if (!parts.length) continue;
    const b = bbox(parts), move: V3 = [x - b.lo[0], y0 - b.lo[1], 0];
    for (const q of parts) { q.o = add(q.o, move); q.cuts = q.cuts.map((c) => ({ n: c.n, q: add(c.q, move) })); }
    x += b.hi[0] - b.lo[0] + 2;
  }
}

/** Toate sursele proiectului; o sursă care nu se poate face rămâne cu eroarea ei */
export async function collect(p: Project): Promise<Collected[]> {
  const beams = p.building?.beams ?? [];
  const inPlan = new Set(beams.map((b) => b.element).filter(Boolean));
  const jobs: [string, SourceKind, string, () => Collected | Promise<Collected>][] = [
    ...p.roofs.map((r) => [r.id, "roof", r.roof.name, () => roofSource(p, r)] as [string, SourceKind, string, () => Promise<Collected>]),
    ...p.trusses.map((t) => [t.id, "truss", t.truss.name, () => trussSource(p, t)] as [string, SourceKind, string, () => Promise<Collected>]),
    ...p.floors.map((f) => [f.id, "floor", f.floor.name, () => floorSource(p, f)] as [string, SourceKind, string, () => Collected]),
    ...p.walls.map((w) => [w.id, "wall", w.wall.name, () => wallSource(p, w)] as [string, SourceKind, string, () => Promise<Collected>]),
    ...beams.flatMap((b) => {
      const el = elementOf(p, b);
      return b.steel || el ? [[b.id, "beam", beamName(p, b), () => (b.steel ? steelBeam(p, b) : beamSource(p, el!, b))] as [string, SourceKind, string, () => Collected | Promise<Collected>]] : [];
    }),
    ...p.elements.filter((e) => !inPlan.has(e.id)).map((e) => [e.id, "beam", e.beam.name, () => beamSource(p, e)] as [string, SourceKind, string, () => Collected]),
    ...p.joints.map((j) => [j.id, "joint", j.name, async () => source(j.id, "joint", j.name, { placed: true, ...(await jointHardware(j)) })] as [string, SourceKind, string, () => Promise<Collected>]),
  ];
  const rest = await Promise.all(jobs.map(async ([id, kind, name, run]) => {
    try { return await run(); } catch (e) { return source(id, kind, name, { count: 0, proposed: 0, error: String(e instanceof Error ? e.message : e) }); }
  }));
  const profiles = (p.structures ?? []).some((st) => st.spec.sections.some((g) => g.steel)) ? await steelProfiles().catch(() => [] as SteelProfile[]) : [];
  const all = [...(await structureSources(p, profiles)), ...rest];
  layAside(all);
  return all;
}

export function exportInfo(p: Project): Info {
  const i = p.info, c = settings.value;
  return {
    project: i.title || p.name, number: i.number, beneficiary: i.beneficiary, location: i.location, phase: i.phase,
    company: c.company, address: c.address, registration: c.registration, contact: c.contact, engineer: c.engineer ? [c.engineer_title, c.engineer].filter(Boolean).join(" ") : "", checker: c.checker,
    date: i.date ? new Date(i.date).toLocaleDateString("ro-RO") : "",
  };
}

export const countOf = (s: Collected, o: ExportOptions) => Math.max(0, Math.round(o.counts[s.id] ?? s.proposed));

/** Modelul trimis spre Rust: doar sursele cu bucăți */
export function exportModel(p: Project, all: Collected[], o: ExportOptions): ExportModel {
  return {
    info: exportInfo(p), waste: o.waste,
    sources: all.map((s) => ({ ...s, count: countOf(s, o) })).filter((s) => s.count > 0 && !s.error),
  };
}
