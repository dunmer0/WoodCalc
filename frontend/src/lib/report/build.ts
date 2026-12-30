// Calculează elementele alese pentru breviar și le aduce la o formă comună: date de intrare, figuri,
// blocuri de verificare (SLU / SLS cu valorile și relațiile din EC5), îmbinări, combinații.
import { analyzeBeam, analyzeConnector, analyzeFloor, analyzeJoint, analyzeRoof, analyzeTruss, analyzeWall, checkMemberFire, checkMemberForces, nmDiagram } from "../api";
import { analyzeNode, memberSize } from "../nodes/nodes";
import { plateText } from "../nodes/plateSetup";
import { analyzeShoe, type Anchors } from "../nodes/shoe";
import { analyzeAssembly } from "../nodes/assembly";
import { floorAnalysisInput, seismicSite, wallFloorInput, wallFloorsInput, wallSourceInput, type ElementState, type FloorState, type JointState, type Project, type RoofState, type TrussState, type WallState } from "../project.svelte";
import {
  ACTION_KINDS, DEFLECTION_CATEGORIES, LOAD_LEVELS, LTB_SUPPORTS, ltbEffective, DIRECTIONS, FASTENER_KINDS, JOINT_TYPES, PARALLEL_WEBS, ROOF_WEBS, TRUSS_ROLES, durationLabel, fmtNum,
  type Action, type BeamAnalysis, type BeamElement, type CheckResult, type ElementLoad, type JointReport, type JointSpec, type MemberDesign,
  type GeneratedResult, type HipResult, type HipRoof, type ValleyResult, type ValleyRoof, type MemberReport, type RoofAnalysis, type RoofGeometry, type RoofLayout, type PurlinResult, type TrussAnalysis, type TrussLayout,
  type WallAnalysis, type WallSpec, type DesignForces, type AxialMember, type ElementReport, type PanelGirder, type PanelResult,
  type NmDiagram, type NmPoint, type FireDesign, type FireReport, eaveText,
} from "../types";
import { panelGroups, panelSummary } from "../element/panel";
import { DECK_KINDS, deckState, hasShell, loadsOn, WALL_KINDS, wallLen, wallState } from "../structure/structureShell";
import { analyzeStructure3d, barName, groupLabel, joinedOf, overhangText, SIDES, spacedOf, type Structure3dAnalysis, type StructureSpec, type StructureState } from "../structure/structure3d";
import { analyzeNotch } from "../joints/notch";
import { analyzeSeat, SEAT_POSITIONS, seatText, type SeatGeometry, type SeatSpec } from "../joints/seat";
import { analyzePlanSteelBeam, buildingLoadPaths, loadPathsInput, planBeamInput, wallLength, type LoadPaths, type PlanBeam, type SteelCheck } from "../building/building";
import { plainActions, projectActions, snap } from "../util";
import { analyzeFoundation, foundationActions } from "../foundation/foundation";

export type Fig =
  | { kind: "beam"; element: BeamElement; a: BeamAnalysis; actions: Action[] }
  | { kind: "diagrams"; a: BeamAnalysis; combo: number; n: boolean }
  | { kind: "roof"; g: RoofGeometry; a: RoofAnalysis }
  | { kind: "roof_elevation"; layout: RoofLayout; purlin: PurlinResult; index: number }
  | { kind: "hip_plan"; g: RoofGeometry; hip: HipRoof; a: HipResult }
  | { kind: "valley_plan"; g: RoofGeometry; v: ValleyRoof; a: ValleyResult }
  | { kind: "gen_plan"; a: GeneratedResult; view: "plan" | "3d" }
  | { kind: "truss"; layout: TrussLayout; a: TrussAnalysis; view: "util" | "n" | "m" }
  | { kind: "wall"; wall: WallSpec; a: WallAnalysis }
  | { kind: "structure"; spec: StructureSpec; a: Structure3dAnalysis | null }
  | { kind: "seat"; spec: SeatSpec; geometry: SeatGeometry }
  | { kind: "nm"; diagram: NmDiagram; points: NmPoint[]; trajectory: { n: number; m: number }[]; caption: string };

export interface CheckGroup { title: string; checks: CheckResult[]; report?: MemberReport; /** Grup de foc: carbonizarea și secțiunea rămasă */ fire?: FireReport }
/** Grupul verificărilor la foc, pe secțiunea rămasă. */
const fireGroup = (minutes: number, where: string, fr: FireReport): CheckGroup => ({ title: `Foc R${f2(minutes, 0)} · ${where}`, checks: fr.report.checks, report: fr.report, fire: fr });
const fireData = (f: FireDesign, extra = ""): [string, string] => {
  const e = f.exposure ?? { top: false, bottom: true, left: true, right: true };
  const faces = [e.bottom && "jos", e.top && "sus", e.left && e.right ? "lateralele" : (e.left || e.right) && "o laterală"].filter(Boolean).join(", ");
  return ["Foc SR EN 1995-1-2", `R${f2(f.minutes, 0)}, metoda secțiunii reduse (4.2.2), lemn neprotejat, fețe expuse: ${faces}; gruparea de incendiu Σ G_k + ${f.frequent_leading === false ? "ψ_{2,1}" : "ψ_{1,1}"}·Q_{k,1} + Σ ψ_{2,i}·Q_{k,i}${extra}`];
};
export interface Block { title: string; info?: string; util: number; lines: string[]; groups: CheckGroup[]; figs: Fig[] }
export interface Table { title: string; head: string[]; rows: string[][]; wide?: boolean }
export interface JointItem { title: string; description?: string; spec?: JointSpec | null; report: JointReport }
export interface ComboRow { name: string; util: number; gov: boolean }
export type SectionKind = "beam" | "steel" | "roof" | "truss" | "structure" | "joint" | "wall" | "floor";
export interface Section {
  id: string; kind: SectionKind; label: string; title: string; subtitle: string; util: number;
  data: [string, string][]; tables: Table[]; figs: Fig[]; blocks: Block[]; joints: JointItem[];
  combos: ComboRow[]; notes: string[]; error?: string;
}

export const KIND_LABELS: Record<SectionKind, string> = {
  beam: "Elemente individuale", steel: "Grinzi metalice (SR EN 1993-1-1)", roof: "Șarpante pe scaune", truss: "Ferme", structure: "Structuri 3D (calcul spațial cu bare)", joint: "Îmbinări", wall: "Pereți timberframe", floor: "Planșee",
};

const f2 = (x: number, d = 2) => fmtNum(x, d);
export const memberText = (m: MemberDesign) =>
  `${m.material} · ${m.section.b}×${m.section.h} mm · clasa de serviciu ${m.service_class.slice(2)}${m.k_sys !== 1 ? ` · k_{sys} = ${f2(m.k_sys)}` : ""}`;
const stabilityText = (m: MemberDesign) => {
  const s = m.stability;
  const parts = [
    s.l_ef_y !== null ? (s.beta_y && s.beta_y !== 1 ? `L_{f,y} = β_y·L_y = ${f2(s.beta_y)}·${f2(s.l_ef_y)} = ${f2(s.beta_y * s.l_ef_y)} m` : `L_{f,y} = ${f2(s.l_ef_y)} m`) : "",
    s.l_ef_z !== null ? (s.beta_z && s.beta_z !== 1 ? `L_{f,z} = β_z·L_z = ${f2(s.beta_z)}·${f2(s.l_ef_z)} = ${f2(s.beta_z * s.l_ef_z)} m` : `L_{f,z} = ${f2(s.l_ef_z)} m`) : "",
    s.l_ef_ltb !== null
      ? (s.ltb_case
        ? `L_{ef} (deversare, EC5 Tabel 6.1: ${LTB_SUPPORTS.find((c) => c.id === s.ltb_case!.support)?.label}, încărcare ${LOAD_LEVELS.find((c) => c.id === s.ltb_case!.level)?.label}) = ${f2(ltbEffective(s.l_ef_ltb, m.section.h, s.ltb_case))} m, din ℓ = ${f2(s.l_ef_ltb)} m`
        : `L_{ef} (deversare) = ${f2(s.l_ef_ltb)} m`)
      : "",
  ].filter(Boolean);
  return parts.length ? parts.join(" · ") : "automat / fără";
};
const forcesText = (f: DesignForces) =>
  [`N = ${f2(f.n)} kN`, `M_y = ${f2(f.m_y)} kNm`, f.m_z ? `M_z = ${f2(f.m_z)} kNm` : "", `V_z = ${f2(f.v_z)} kN`, f.v_y ? `V_y = ${f2(f.v_y)} kN` : ""]
    .filter(Boolean).join(" · ");
const stripLead = (c: CheckResult[]) => c.map((x) => ({ ...x, title: x.title.replace(/ \(predominantă: .*\)/, "") }));
const actionName = (actions: Action[], i: number) => actions[i]?.name ?? `A${i + 1}`;

function loadText(l: ElementLoad): [string, string] {
  const s = l.load;
  const dir = (d: string) => DIRECTIONS.find((x) => x.id === d)?.label.toLowerCase() ?? d;
  switch (s.type) {
    case "area": return [`${f2(s.value)} kN/m²`, `pe suprafață, ${dir(s.direction)}`];
    case "line": return [`${f2(s.value)} kN/m`, `liniară, ${dir(s.direction)}`];
    case "line_range": return [`${f2(s.value)}${s.value_end !== null && s.value_end !== undefined ? ` → ${f2(s.value_end)}` : ""} kN/m`, `pe x = ${f2(s.x1)}–${f2(s.x2)} m, ${dir(s.direction)}`];
    case "point": return [`${f2(s.value)} kN`, `concentrată la x = ${f2(s.x)} m, ${dir(s.direction)}`];
    case "snow": return [`×${f2(s.factor)}`, `zăpadă CR 1-1-3${s.alpha_deg !== null ? `, α = ${s.alpha_deg}°` : ""}`];
  }
}
function loadsTable(title: string, loads: ElementLoad[], actions: Action[]): Table | null {
  if (!loads.length) return null;
  return { title, head: ["Acțiune", "Valoare", "Mod de aplicare"], rows: loads.map((l) => [actionName(actions, l.action), ...loadText(l)]) };
}

/** Blocul unei bare calculate ca grindă (SLU în combinația determinantă + SLS pe deschideri). */
function beamBlock(title: string, member: MemberDesign | null, a: BeamAnalysis, diagrams: boolean, withN = true): Block {
  const c = a.governing !== null ? a.combos[a.governing] : null;
  const lines: string[] = [];
  if (c) {
    lines.push(`Combinația determinantă: ${c.combination.name} (durata ${durationLabel(c.combination.duration).toLowerCase()}), la x = ${f2(c.governing_x)} m: N = ${f2(c.governing_n)} kN · M = ${f2(c.governing_m)} kNm · V = ${f2(c.governing_v)} kN`);
    lines.push(`Reacțiuni de calcul: ${c.reactions.map((r, i) => `R${i + 1} = ${f2(r.fz)} kN`).join(" · ")}`);
  }
  const groups: CheckGroup[] = [];
  if (a.panel) {
    lines.push(`Panou Vierendeel pe grosime: ${panelSummary(a.panel)}`, ...a.panel.notes.slice(1));
    groups.push(...panelChecks(a.panel));
  } else if (c) groups.push({ title: `SLU · ${c.combination.name}`, checks: c.report.checks, report: c.report });
  if (a.deck) {
    const d = a.deck;
    lines.push(`Secțiune T cu placă OSB/3 ${f2(d.deck.t, 0)} mm (EC5 Anexa B, metoda γ): tije ⌀${f2(d.deck.fastener.d, 1)}×${f2(d.deck.fastener.length, 0)} la ${d.deck.spacing_max ? `${f2(d.deck.spacing, 0)} mm la reazeme … ${f2(d.deck.spacing_max, 0)} mm la mijloc` : `${f2(d.deck.spacing, 0)} mm`}${d.deck.rows > 1 ? `, ${d.deck.rows} rânduri` : ""} · b_ef = ${f2(d.b_ef, 0)} mm · K_ser = ${f2(d.k_ser, 0)} N/mm · γ₁ = ${f2(d.sls_inst.gamma[0])} · (EI)_ef = ${f2(d.sls_inst.ei_ef / 1e9, 0)} kNm² (grinda singură ${f2(d.ei_joist / 1e9, 0)} kNm²)`);
  }
  for (const s of a.sls) {
    const part = a.parts[s.part];
    const name = part.kind === "span" ? `deschiderea ${a.parts.filter((p) => p.kind === "span").indexOf(part) + 1} (L = ${f2(part.projected)} m)` : `consola (L = ${f2(part.projected)} m)`;
    groups.push({ title: `SLS · ${name}`, checks: stripLead(s.checks) });
  }
  if (a.fire) groups.push(fireGroup(a.fire.design.minutes, `${a.fire.combination.name}, la x = ${f2(a.fire.governing_x)} m: N = ${f2(a.fire.governing_n)} kN · M = ${f2(a.fire.governing_m)} kNm · V = ${f2(a.fire.governing_v)} kN`, a.fire.report));
  return {
    title, info: member ? memberText(member) : undefined, util: a.max_utilization, lines, groups,
    figs: diagrams && c && a.governing !== null ? [{ kind: "diagrams", a, combo: a.governing, n: withN }] : [],
  };
}

function girderText(gd: PanelGirder): string {
  return `fețele lucrează ca grindă Vierendeel pe grosime: panou de ${gd.thickness} mm, traverse ${gd.post.section.b}×${gd.post.section.h} la ${f2(gd.post_spacing)} m, ${gd.count} tije ${FASTENER_KINDS.find((k) => k.id === gd.fastener.kind)?.label.toLowerCase()} Ø${gd.fastener.d}×${gd.fastener.length} în fiecare capăt (${(gd.joint_kind ?? "axial") === "axial" ? `traversa între tălpi, șuruburi axiale în capul ei, brațul z = ${gd.a1} mm` : `traversa alăturată tălpii, a₁ = ${gd.a1} mm, a₃ = ${gd.a3} mm`})${gd.k_r ? `, k_r = ${f2(gd.k_r)} kNm/rad dat` : ""}; paie ${gd.straw_density} kg/m³ doar ca greutate; miezul și tencuiala nu se iau în calcul la rezistență`;
}

/** Verificările panoului Vierendeel: tălpi, traverse, noduri. */
function panelChecks(pr: PanelResult): CheckGroup[] {
  const reports = [pr.top_chord.report, pr.bottom_chord.report, pr.post.report, null];
  return panelGroups(pr).map((g, i) => ({ title: `SLU · ${g.title}`, checks: g.checks, ...(reports[i] ? { report: reports[i]! } : {}) }));
}

/** Bară axială (pop, contrafișă, clește) sau cosoroabă: rezultatul pe combinația determinantă. */
function axialBlock(title: string, member: MemberDesign | null, r: ElementReport, util: number, lines: string[] = []): Block {
  const c = r.governing !== null ? r.results[r.governing] : null;
  const groups: CheckGroup[] = c ? [{ title: `SLU · ${c.combination.name} · ${forcesText(c.forces)}`, checks: c.report.checks, report: c.report }] : [];
  if (r.fire) groups.push(fireGroup(r.fire.report.charring.minutes, `${r.fire.combination.name} · ${forcesText(r.fire.forces)}`, r.fire.report));
  return { title, info: member ? memberText(member) : undefined, util, lines, groups, figs: [] };
}

const combosOf = (a: BeamAnalysis): ComboRow[] => a.combos.map((c, i) => ({ name: c.combination.name, util: c.report.max_utilization, gov: i === a.governing }));

function empty(id: string, kind: SectionKind, label: string, title: string): Section {
  return { id, kind, label, title, subtitle: "", util: 0, data: [], tables: [], figs: [], blocks: [], joints: [], combos: [], notes: [] };
}

const actionsOf = projectActions;

// ---------------- Grinzi / căpriori individuali ----------------
async function beamSection(p: Project, el: ElementState, o: { diagrams: boolean }): Promise<Section> {
  const b = snap(el.beam);
  const s = empty(el.id, "beam", "Element", b.name);
  const m = b.member;
  s.subtitle = memberText(m);
  if (el.mode === "direct") {
    const r = await checkMemberForces(m, el.direct.forces, el.direct.duration);
    s.data.push(["Mod de calcul", "eforturi de calcul introduse direct"], ["Secțiune", memberText(m)], ["Flambaj / deversare", stabilityText(m)],
      ["Durata", durationLabel(el.direct.duration)], ["Eforturi de calcul", forcesText(el.direct.forces)]);
    const f = el.direct.forces;
    const figs: Fig[] = [];
    if (o.diagrams && Math.abs(f.n) > 0.01) {
      const d = await nmDiagram({ ...m, bearing: null }, el.direct.duration, "y", Math.abs(f.m_z));
      figs.push({ kind: "nm", diagram: d, points: [{ n: f.n, m: f.m_y, label: "eforturi de calcul", main: true }], trajectory: [], caption: "Diagrama de interacțiune N–M_y (EC5 6.2–6.3), cu punctul de calcul" });
    }
    const groups: CheckGroup[] = [{ title: "SLU · eforturi directe", checks: r.checks, report: r }];
    let util = r.max_utilization;
    if (b.fire) {
      const k = el.direct.eta_fi ?? 0.6;
      const fr = await checkMemberFire(m, b.fire, { n: f.n * k, m_y: f.m_y * k, m_z: f.m_z * k, v_z: f.v_z * k, v_y: f.v_y * k, m_x: (f.m_x ?? 0) * k });
      s.data.push(fireData(b.fire).map((t) => t.replace(/; gruparea de incendiu.*/, `; eforturile la foc E_{d,fi} = η_{fi}·E_d, η_{fi} = ${f2(k)} (2.4.2)`)) as [string, string]);
      groups.push(fireGroup(b.fire.minutes, `η_fi = ${f2(k)}`, fr));
      util = Math.max(util, fr.report.max_utilization);
    }
    s.blocks.push({ title: b.name, util, lines: [], groups, figs });
    s.util = util;
    return s;
  }
  const actions = actionsOf(p);
  const a = await analyzeBeam(b, actions, snap(p.snow), snap(p.wind), seismicSite(p));
  const bm = b.beam;
  const sup = bm.supports.map((x) => ({ pinned: "articulat", roller: "simplu rezemat", fixed: "încastrat" })[x]).join(" – ");
  s.data.push(
    ["Secțiune", memberText(m)],
    ["Schema statică", `${bm.spans.length === 1 ? "o deschidere" : `${bm.spans.length} deschideri`}: ${bm.spans.map((x) => f2(x)).join(" + ")} m (pe proiecție) · reazeme: ${sup}`],
  );
  if (bm.cantilever_left || bm.cantilever_right) s.data.push(["Console", `stânga ${f2(bm.cantilever_left ?? 0)} m · dreapta ${f2(bm.cantilever_right ?? 0)} m`]);
  s.data.push(["Panta", `${bm.slope_deg}°`]);
  if (b.tributary_width) s.data.push(["Lățime aferentă (interax)", `${f2(b.tributary_width)} m`]);
  s.data.push(["Greutate proprie", b.self_weight ? `inclusă automat, ${f2(a.self_weight, 3)} kN/m` : "neinclusă"]);
  s.data.push(["Flambaj / deversare", stabilityText(m)]);
  s.data.push(["Limita de săgeată", DEFLECTION_CATEGORIES.find((c) => c.id === b.sls.category)?.label ?? b.sls.category]);
  if (b.fire) s.data.push(fireData(b.fire));
  if (a.snow_drift) {
    const d = a.snow_drift, c = b.snow_drift?.cause;
    s.data.push(["Zăpadă aglomerată CR 1-1-3", `${c?.type === "valley" ? "dolie (5.3)" : c?.obstacle.type === "building" ? `construcție mai înaltă cu h = ${f2(c.h)} m (5.5)` : `parapet cu h = ${f2(c?.type === "obstacle" ? c.h : 0)} m (6.1)`}, la ${b.snow_drift?.at_end ? "capătul din dreapta" : "capătul din stânga"}: μ = ${f2(d.mu_near)} → ${f2(d.mu_far)} pe l_s = ${f2(d.length)} m${d.mu_s !== null && d.mu_w !== null ? ` (μ_s = ${f2(d.mu_s)}, μ_w = ${f2(d.mu_w)})` : ""} → ${f2(d.q_near)} … ${f2(d.q_far)} kN/m, ca ipoteză de zăpadă separată`]);
  }
  if (a.wall_wind) {
    const w = a.wall_wind;
    s.data.push(["Vânt pe perete CR 1-1-4", `q_p(z) = ${f2(w.pressure.profile.qp, 3)} kPa, h/d = ${f2(w.pressure.h_over_d)}, A = ${f2(w.area)} m²: zona D c_{pe} = ${f2(w.pressure.cpe)} → presiune ${f2(w.q_pressure)} kN/m; zona ${w.suction.zone} c_{pe} = ${f2(w.suction.cpe)} → suctiune ${f2(w.q_suction)} kN/m`]);
  }
  for (const sd of a.snow) s.data.push(["Zăpadă CR 1-1-3", `s = γ_{Is}·μ_1·C_e·C_t·s_k = ${f2(sd.gamma_is)}·${f2(sd.mu)}·${f2(sd.c_e)}·${f2(sd.c_t)}·${f2(sd.s_k)} = ${f2(sd.s)} kN/m² (α = ${f2(sd.alpha_deg, 1)}°) → ${f2(sd.q)} kN/m`]);
  if (a.wind) s.data.push(["Vânt CR 1-1-4", `zona ${a.wind.zone}, q_p(z) = ${f2(a.wind.wind.profile.qp, 3)} kPa, c_{pe} = ${f2(a.wind.wind.cpe.cpe_neg)} / ${f2(a.wind.wind.cpe.cpe_pos)} → presiune ${f2(a.wind.q_pressure)} kN/m, suctiune ${f2(a.wind.q_suction)} kN/m`]);
  const lt = loadsTable("Încărcări caracteristice pe element", b.loads, actions);
  if (lt) s.tables.push(lt);
  if (a.action_reactions.length) {
    s.tables.push({
      title: "Reacțiuni caracteristice pe acțiuni [kN]",
      head: ["Acțiune", ...a.support_x.map((x, i) => `R${i + 1} (x = ${f2(x)} m)`)],
      rows: a.action_reactions.map((rs, i) => [actionName(a.actions, i), ...rs.map((r) => f2(r.fz))]),
    });
  }
  s.figs.push({ kind: "beam", element: b, a, actions });
  const blk = beamBlock(b.name, null, a, o.diagrams);
  const g = a.governing !== null ? a.combos[a.governing] : null;
  if (o.diagrams && g && a.combos.some((c) => Math.abs(c.governing_n) > 0.01)) {
    const dur = g.combination.duration;
    const same = a.combos.filter((c) => c.combination.duration === dur);
    const d = await nmDiagram({ ...m, bearing: null }, dur, "y", 0);
    blk.figs.push({
      kind: "nm", diagram: d,
      points: same.map((c) => ({ n: c.governing_n, m: c.governing_m, label: c.combination.name, main: c === g })),
      trajectory: g.diagrams.flat().map((p) => ({ n: p.n, m: p.m })),
      caption: `Diagrama de interacțiune N–M_y (EC5 6.2–6.3) pentru durata ${durationLabel(dur).toLowerCase()}: stația determinantă a fiecărei combinații cu această durată (${same.length} din ${a.combos.length}), linia = toate secțiunile combinației ${g.combination.name}`,
    });
  }
  s.blocks.push(blk);
  s.combos = combosOf(a);
  s.util = a.max_utilization;
  return s;
}

// ---------------- Șarpante ----------------
async function roofSection(p: Project, rs: RoofState, o: { diagrams: boolean }): Promise<Section> {
  const roof = snap(rs.roof);
  if (roof.geometry.purlin_x === null || !roof.geometry.ridge_purlin) roof.geometry.rafter_joint = { kind: "continuous" };
  const s = empty(rs.id, "roof", "Șarpantă", roof.name);
  const actions = actionsOf(p);
  const a = await analyzeRoof(roof, actions, snap(p.snow), snap(p.wind), seismicSite(p));
  const g = roof.geometry;
  s.subtitle = roof.outline && a.generated ? `șarpantă generată pe contur · ${roof.outline.points.length} colțuri · α = ${g.slope_deg}°` : roof.hip ? `șarpantă în 4 ape · ${f2(g.span)} × ${f2(roof.hip.length)} m · α = ${g.slope_deg}°` : `${roof.panel ? "șarpantă din panouri PAECO" : "șarpantă pe scaune"} · L = ${f2(g.span)} m · α = ${g.slope_deg}°`;
  if (roof.panel) s.data.push(["Alcătuire", `panouri cu cadru dublu, module de ${f2(g.rafter_spacing)} m, ${roof.panel.per_face} piese pe față la îmbinare; rezemate pe pereți și cap în cap la coamă (articulație), fără pană; ${roof.panel.girder ? girderText(roof.panel.girder) : "fețele identice, fără conlucrare: se calculează o față cu jumătate din fâșia modulului; miezul de paie nu se ia în calcul"}`]);
  const jk = g.rafter_joint?.kind ?? "continuous";
  s.data.push(
    ["Deschidere / pantă", `L = ${f2(g.span)} m · α = ${g.slope_deg}° · streașină ${f2(g.overhang)} m`],
    ["Căpriori", `la ${f2(g.rafter_spacing)} m · ${g.ridge_hinge && !g.ridge_purlin ? "articulați la coamă" : g.ridge_purlin ? "pe pană de coamă" : "fără pană de coamă"} · ${{ continuous: "continui", over_purlin: "înnădiți pe pană", gerber: "cu articulație Gerber", overlap: "petrecuți peste pană" }[jk]}`],
    ["Pane", `${g.purlin_x !== null ? `intermediară la ${f2(g.purlin_x)} m de cosoroabă` : "fără pană intermediară"}${g.ridge_purlin ? (g.ridge_post_on_collar && g.purlin_x !== null ? " · pană de coamă pe popi care stau pe clești" : " · pană de coamă") : ""} · popi la ${f2(g.frame_spacing)} m`],
  );
  if (g.collar) s.data.push(["Clești", g.collar_height ? `la ${f2(g.collar_height)} m peste cosoroabă` : g.collar_height === 0 ? "la nivelul cosoroabelor (tirant)" : "la nivelul penei intermediare"]);
  if (g.collar && g.collar2_height) s.data.push(["Al doilea rând de clești", `la ${f2(g.collar2_height)} m peste cosoroabă`]);
  s.data.push(["Contrafișe", g.brace_offset !== null ? `la ${f2(g.brace_offset)} m de pop, ${g.brace_angle_deg}°` : "fără"]);
  s.data.push(["Învelitoare (G)", `${f2(roof.dead_load)} kN/m² pe pantă`]);
  s.data.push(["Zăpadă / vânt", `${roof.auto_snow ? "zăpada din proiect" : "fără zăpadă automată"} · ${roof.wind_all_zones ? "vânt pe toate zonele F–J (înfășurătoare)" : roof.wind_zone ? `vânt zona ${roof.wind_zone}` : "fără vânt"}`]);
  if (roof.fire && !roof.panel) s.data.push(fireData(roof.fire, "; căpriorii pe fețele date, panele, popii, contrafișele și cleștii pe toate fețele"));
  if (a.rafter.snow_drift) s.data.push(["Zăpadă aglomerată CR 1-1-3", `pe căpriori, la ${roof.snow_drift?.at_end ? "coamă" : "streașină"}: μ = ${f2(a.rafter.snow_drift.mu_near)} → ${f2(a.rafter.snow_drift.mu_far)} pe l_s = ${f2(a.rafter.snow_drift.length)} m, ca ipoteză de zăpadă separată`]);
  const mem = roof.members;
  const rows: [string, MemberDesign | undefined][] = [["Căprior", mem.rafter], ["Pană", mem.purlin], ["Pop", mem.post], ["Contrafișă", mem.brace], ["Clește", g.collar || (g.ridge_post_on_collar && g.purlin_x !== null && g.ridge_purlin) ? mem.collar : undefined], ["Cosoroabă", mem.wall_plate], ["Talpă sub pop", g.post_sills ? mem.sill : undefined]];
  s.tables.push({ title: "Secțiuni", head: ["Element", "Material", "b × h [mm]", "Clasa de serviciu", "Flambaj / deversare"], rows: rows.filter((r) => r[1]).map(([n, m]) => [n, m!.material, `${m!.section.b} × ${m!.section.h}`, m!.service_class.slice(2), stabilityText(m!)]) });
  const lt = loadsTable("Încărcări suplimentare pe căprior", roof.rafter_loads, actions);
  if (lt) s.tables.push(lt);
  if (a.rafter_wind.length) {
    s.tables.push({
      title: `Vânt pe căprior, toate pozițiile (CR 1-1-4${a.wind_e ? `, e = ${f2(a.wind_e.e0)} m la 0°, ${f2(a.wind_e.e90)} m la 90°` : ""})`,
      head: ["Poziția căpriorului", "Zone pe căprior", "w suctiune [kN/m]", "w presiune [kN/m]"],
      rows: a.rafter_wind.map((c) => [c.label, c.strips.map((x) => `${x.zone} ${f2(x.x1)}–${f2(x.x2)} m`).join(" · ") + (c.eave ? ` · ${eaveText(c.eave)}` : ""), c.strips.map((x) => f2(x.q_suction)).join(" / ") + (c.eave ? ` / streașină ${f2(c.eave.q_suction)}` : ""), c.action_pressure === null ? "–" : c.strips.map((x) => f2(x.q_pressure)).join(" / ") + (c.eave ? ` / streașină ${f2(c.eave.q_pressure)}` : "")]),
    });
    if (a.rafter_wind.some((c) => c.eave)) s.data.push(["Vânt sub streașină", "pe fața de jos, presiunea zonei de perete alăturate (CR 1-1-4, 4.2.1(4)), în locul celei interioare; la ridicare, sucțiunea de sub streașină (favorabilă) nu se ia în calcul; valoarea „streașină” se adună la zona de deasupra"]);
  }
  if (roof.hip && a.hip) {
    const h = a.hip;
    s.data.push(["Acoperiș în 4 ape", `clădire ${f2(g.span)} × ${f2(roof.hip.length)} m · fronturi cu panta ${f2(h.end_slope_deg)}° (proiecție ${f2(h.end_run)} m) · coama ${f2(h.ridge_length)} m la ${f2(h.height)} m · căprior de colț ${f2(h.hip_true_length)} m, pantă ${f2(h.hip_slope_deg)}°`]);
    s.figs.push({ kind: "hip_plan", g, hip: roof.hip, a: h });
  }
  if (roof.valley && a.valley) {
    const v = a.valley;
    s.data.push(["Dolie", `aripă de ${f2(roof.valley.wing_span)} m cu aceeași pantă, ${v.valleys > 1 ? "în T (două dolii)" : "în L (o dolie)"} · căprior de dolie ${f2(v.true_length)} m, pantă ${f2(v.slope_deg)}°, la 45° în plan`]);
    s.figs.push({ kind: "valley_plan", g, v: roof.valley, a: v });
  }
  if (roof.outline && a.generated) {
    const r = a.generated.roof;
    const n = (k: string) => r.lines.filter((l) => l.kind === k).length;
    s.data.push(["Contur", r.outline.map((q, i) => `${i + 1}(${f2(q[0])}; ${f2(q[1])})`).join(" · ")]);
    const sl = r.slopes ?? [];
    if (sl.some((x) => Math.abs(x - r.slope_deg) > 1e-9)) s.data.push(["Pantele pereților", sl.map((x, i) => `${i + 1}–${(i + 1) % sl.length + 1}: ${x === 90 ? "fronton" : `${f2(x)}°`}`).join(" · ")]);
    s.data.push(["Acoperiș generat", `${sl.some((x) => Math.abs(x - r.slope_deg) > 1e-9) ? "pante diferite pe pereți (schelet drept ponderat)" : `pante egale ${f2(r.slope_deg)}°, muchiile pe bisectoare (45° în plan la colțuri drepte)`} · ${n("ridge")} coame, ${n("hip")} căpriori de colț, ${n("valley")} dolii · coama cea mai înaltă ${f2(r.max_height)} m · apa cea mai adâncă ${f2(r.max_depth)} m · ${f2(r.area_plan)} m² în plan, ${f2(r.area_true)} m² pe pantă`]);
    const gd = a.generated.rafter_depth ?? r.max_depth;
    s.data.push(["Ipoteze", `căpriorul curent, penele și popii se calculează pentru apa cea mai solicitată dintre cele mai adânci de fiecare pantă (${f2(gd)} m la ${f2(a.generated.rafter_slope_deg ?? r.slope_deg)}°, deschidere echivalentă ${f2(2 * gd)} m); căpriorii de colț și doliile se calculează ca la un colț drept, încărcați cu ciungii de pe ambele ape; muchiile care pornesc din interiorul acoperișului se iau pe porțiunea lor reală, cu ciungi lungi până la pereți (acoperitor) și pop sub capătul de jos${a.generated.unchecked.length ? `; ${a.generated.unchecked.length} muchii foarte scurte nu se calculează separat` : ""}`]);
    s.figs.push({ kind: "gen_plan", a: a.generated, view: "plan" }, { kind: "gen_plan", a: a.generated, view: "3d" });
  }
  s.figs.push({ kind: "roof", g, a });
  a.purlins.forEach((pu, i) => s.figs.push({ kind: "roof_elevation", layout: a.layout, purlin: pu, index: i }));

  s.blocks.push(beamBlock(a.rafter_right ? "Căprior stânga (apa expusă la vânt)" : "Căprior", mem.rafter, a.rafter, o.diagrams));
  if (a.rafter_right) s.blocks.push(beamBlock("Căprior dreapta", mem.rafter, a.rafter_right, o.diagrams));
  if (a.thrust) s.notes.push(`Împingerea la cosoroabe (SLU): H_d = ${f2(Math.abs(a.thrust.design_max))} kN pe căprior = ${f2(Math.abs(a.thrust.design_per_m))} kN/m (${a.thrust.combination}).`);
  if (a.ridge_collar) {
    const rc = a.ridge_collar;
    s.blocks.push(axialBlock(`Clește sub popul de coamă (cel mai solicitat: popul ${rc.post + 1})`, mem.collar ?? null, rc.member.report, rc.member.max_utilization, [
      `Cadrul scaunului: căpriorii perechii, cleștele prins de ei deasupra penei (deschidere ${f2(rc.span)} m), popul de coamă pe mijloc. Din 1 kN la coamă: popul ${Math.round(rc.post_share * 100)}%, cleștele N = ${f2(rc.n_unit)} kN (întindere), M = ${f2(rc.m_unit)} kNm; căpriorii scaunului +${f2(Math.abs(rc.rafter_n_unit))} kN compresiune.`,
    ]));
    s.blocks.push({
      title: "Căpriorul de la scaun (cu forța de la coamă)", util: rc.rafter.max_utilization,
      lines: [`Eforturile căpriorului din combinația lui determinantă + cele din forța de calcul de la coamă P_d = ${f2(rc.rafter.p_d)} kN (${rc.rafter.combination}), prin cadrul scaunului (acoperitor: combinații diferite însumate)`],
      groups: [{ title: `SLU · ${forcesText(rc.rafter.forces)}`, checks: rc.rafter.report.checks, report: rc.rafter.report }], figs: [],
    });
  }
  if (a.collar) s.blocks.push(axialBlock(a.collar.name, mem.collar ?? null, a.collar.report, a.collar.max_utilization, [`L = ${f2(a.collar.length)} m`]));
  if (a.collar2) s.blocks.push(axialBlock(a.collar2.name, mem.collar ?? null, a.collar2.report, a.collar2.max_utilization, [`L = ${f2(a.collar2.length)} m`]));
  if (a.collar_wall) {
    const st = a.collar_wall.stud;
    s.blocks.push({
      title: st.name, util: st.max_utilization,
      lines: [st.description, `Forța din clește = ${f2(a.collar_wall.collar_factor)}·H; la talpa de jos ${f2(a.collar_wall.base_factor)}·H spre exterior`,
        `Deplasarea orizontală a capului peretelui (informativ): w_inst = ${f2(a.collar_wall.displacement.w_inst)} mm, w_fin = ${f2(a.collar_wall.displacement.w_fin)} mm (${a.collar_wall.displacement.combination}); pe 1 kN: încovoiere ${f2(a.collar_wall.displacement.bending_per_kn)}, lunecare cap ${f2(a.collar_wall.displacement.top_slip_per_kn)}, lunecare clește ${f2(a.collar_wall.displacement.collar_slip_per_kn)} mm`],
      groups: [{ title: `SLU · ${st.combination} · ${forcesText(st.forces)}`, checks: st.report.checks, report: st.report }], figs: [],
    });
  }
  for (const pl of a.wall_plates ?? []) {
    s.blocks.push(axialBlock(pl.name, mem.wall_plate ?? null, pl.report, pl.max_utilization, [
      `${f2(pl.length)} m, ${pl.anchors} ancore la ${f2(pl.anchor_spacing)} m`,
      `Pe căprior: apăsare ${f2(pl.press_d)} kN · orizontal ${f2(pl.horizontal_d)} kN · ridicare ${f2(pl.uplift_d)} kN; pe ancoră: forfecare ${f2(pl.anchor_shear_d)} kN, smulgere ${f2(pl.anchor_tension_d)} kN`,
      ...(pl.scaun ? [`La căpriorul scaunului (pop de coamă pe clește, căpriori articulați pe ambele cosoroabe): apăsare ${f2(pl.scaun.press_d)} kN · orizontal ${f2(pl.scaun.horizontal_d)} kN; forța în plus pusă în poziția cea mai defavorabilă și toată pe o ancoră`] : []),
    ]));
  }
  const axUtil = (x: AxialMember) => Math.max(x.max_utilization, x.sill?.max_utilization ?? 0);
  for (const pu of a.purlins) {
    const blk = beamBlock(pu.name, mem.purlin, pu.analysis, o.diagrams, false);
    blk.lines.push(`${pu.rafters} căpriori pe pană`);
    if (pu.lateral) blk.lines.push(`Forța orizontală de la căpriori H_d = ${f2(pu.lateral.h_d)} kN pe căprior (încovoiere oblică); la capul popilor: ${pu.lateral.post_top_d.map((x) => f2(x)).join(" / ")} kN`);
    s.blocks.push(blk);
    for (const [list, word, m] of [[pu.posts, "Pop", mem.post], [pu.braces, "Contrafișă", mem.brace]] as const) {
      if (!list.length) continue;
      const w = list.reduce((best, x) => (axUtil(x) > axUtil(best) ? x : best), list[0]);
      const blk2 = axialBlock(`${word} – ${pu.name.toLowerCase()} (cel mai solicitat din ${list.length}: ${w.name})`, m, w.report, axUtil(w), [
        `L = ${f2(w.length)} m · forțe caracteristice: ${w.n_per_action.map((n, k) => `${actionName(pu.analysis.actions, k)} ${f2(n)} kN`).join(" · ")}`,
      ]);
      if (w.sill) blk2.groups.push({ title: `Talpa de sub pop · ${w.sill.combination} · F = ${f2(w.sill.force_d)} kN`, checks: w.sill.report.checks, report: w.sill.report });
      s.blocks.push(blk2);
    }
  }
  if (a.generated && roof.outline) {
    const gm = roof.outline.hip;
    a.generated.checks.forEach((c, i) => {
      const valley = c.kind === "valley";
      const b = beamBlock(`${valley ? "D" : "C"}${i + 1} · ${c.name}`, gm, c.analysis, o.diagrams);
      b.lines.push(`Încărcat cu reacțiunile ciungilor de pe ambele ape (${c.jacks.length} ciungi), pe acțiuni`);
      for (const sp of c.supports) b.lines.push(`${sp.name}: ${sp.v_per_action.map((x, k) => `${actionName(c.analysis.actions, k)} ${f2(x)} kN`).join(" · ")}`);
      s.blocks.push(b);
      if (c.jack) s.blocks.push(beamBlock(`Ciung cel mai solicitat la ${valley ? "D" : "C"}${i + 1} (${c.jack_label})`, mem.rafter, c.jack, o.diagrams));
      for (const pp of [c.purlin_corner_post, c.top_post, c.bottom_post ?? null]) {
        if (!pp) continue;
        s.blocks.push(axialBlock(`${pp.name} (${valley ? "D" : "C"}${i + 1})`, mem.post, pp.report, pp.max_utilization, [
          `L = ${f2(pp.length)} m · forțe caracteristice: ${pp.n_per_action.map((n, k) => `${actionName(c.analysis.actions, k)} ${f2(n)} kN`).join(" · ")}`,
        ]));
      }
    });
  }
  if (a.valley && roof.valley) {
    const v = a.valley;
    const vb = beamBlock("Căprior de dolie", roof.valley.valley, v.valley, o.diagrams);
    vb.lines.push(`Încărcat cu reacțiunile de jos ale ciungilor de dolie de pe ambele ape (${v.jacks.length} ciungi, articulați pe pană pentru aceste reacțiuni), pe acțiuni`);
    for (const sp of v.supports) vb.lines.push(`${sp.name}: ${sp.v_per_action.map((x, k) => `${actionName(v.valley.actions, k)} ${f2(x)} kN`).join(" · ")}`);
    s.blocks.push(vb);
    if (v.jack) {
      const jb = beamBlock(`Ciung de dolie cel mai solicitat (${v.jack_label})`, mem.rafter, v.jack, o.diagrams);
      jb.lines.push(`Ciungi calculați: ${v.jacks.map((j) => `${j.end_face ? "aripă" : "apa principală"} ${f2(j.pos)} m: ${Math.round(j.max_utilization * 100)}%`).join(" · ")}`);
      s.blocks.push(jb);
    }
    for (const pp of [v.purlin_corner_post, v.top_post]) {
      if (!pp) continue;
      s.blocks.push(axialBlock(pp.name, mem.post, pp.report, pp.max_utilization, [
        `L = ${f2(pp.length)} m · forțe caracteristice: ${pp.n_per_action.map((n, k) => `${actionName(v.valley.actions, k)} ${f2(n)} kN`).join(" · ")}`,
      ]));
    }
  }
  if (a.hip && roof.hip) {
    const h = a.hip;
    const hb = beamBlock("Căprior de colț", roof.hip.hip, h.hip, o.diagrams);
    hb.lines.push(`Încărcat cu reacțiunile verticale ale ciungilor de pe ambele ape (${h.jacks.length} ciungi), pe acțiuni; reazemă în colțul pereților${h.purlin_corner_post ? ", în colțul penelor intermediare" : ""} și la capătul coamei`);
    for (const sp of h.hip_supports) hb.lines.push(`${sp.name}: ${sp.v_per_action.map((v, k) => `${actionName(h.hip.actions, k)} ${f2(v)} kN`).join(" · ")}`);
    s.blocks.push(hb);
    if (h.jack) {
      const jb = beamBlock(`Ciung cel mai solicitat (${h.jack_label})`, mem.rafter, h.jack, o.diagrams);
      jb.lines.push(`Ciungi calculați: ${h.jacks.map((j) => `${j.end_face ? "front" : "apa lungă"} ${f2(j.pos)} m: ${Math.round(j.max_utilization * 100)}%`).join(" · ")}`);
      s.blocks.push(jb);
    }
    s.blocks.push(beamBlock("Căprior în mijlocul frontului", mem.rafter, h.end_rafter, o.diagrams));
    if (h.end_purlin) {
      const ep = h.end_purlin;
      s.blocks.push(beamBlock(ep.name, mem.purlin, ep.analysis, o.diagrams, false));
      if (ep.posts.length) {
        const w = ep.posts.reduce((best, x) => (axUtil(x) > axUtil(best) ? x : best), ep.posts[0]);
        s.blocks.push(axialBlock(`Pop – pană intermediară front (cel mai solicitat din ${ep.posts.length}: ${w.name})`, mem.post, w.report, axUtil(w), [`L = ${f2(w.length)} m`]));
      }
    }
    for (const pp of [h.purlin_corner_post, h.ridge_end_post]) {
      if (!pp) continue;
      s.blocks.push(axialBlock(pp.name, mem.post, pp.report, pp.max_utilization, [
        `L = ${f2(pp.length)} m · forțe caracteristice: ${pp.n_per_action.map((n, k) => `${actionName(h.hip.actions, k)} ${f2(n)} kN`).join(" · ")}`,
      ]));
    }
  }
  for (const j of a.joints ?? []) s.joints.push({ title: j.name, description: j.description, spec: j.spec, report: j.report });
  s.combos = combosOf(a.rafter);
  s.util = a.max_utilization;
  return s;
}

// ---------------- Ferme ----------------
async function trussSection(p: Project, ts: TrussState): Promise<Section> {
  const t = snap(ts.truss);
  const s = empty(ts.id, "truss", "Fermă", t.name);
  const actions = actionsOf(p);
  const a = await analyzeTruss(t, actions, snap(p.snow), snap(p.wind), seismicSite(p));
  const tt = t.truss;
  const type = tt.kind === "roof" ? `fermă de acoperiș · ${ROOF_WEBS.find((w) => w.id === tt.web)?.label ?? tt.web}`
    : tt.kind === "parallel" ? `grindă cu zăbrele cu tălpi paralele · ${PARALLEL_WEBS.find((w) => w.id === tt.web)?.label ?? tt.web}`
    : `fermă desenată (${tt.nodes.length} noduri, ${tt.bars.length} bare)`;
  s.subtitle = `${type} · L = ${f2(a.layout.span)} m`;
  s.data.push(["Tip", type]);
  if (tt.kind === "roof") s.data.push(["Geometrie", `L = ${f2(tt.span)} m · α = ${tt.slope_deg}° · streașină ${f2(tt.overhang)} m · ${tt.panels} panouri`]);
  else if (tt.kind === "parallel") s.data.push(["Geometrie", `L = ${f2(tt.span)} m · h = ${f2(tt.height)} m · ${tt.panels} panouri`]);
  else s.data.push(["Geometrie", `L = ${f2(a.layout.span)} m · h = ${f2(a.layout.height)} m`]);
  s.data.push(
    ["Interax ferme", `${f2(t.spacing)} m`],
    ["Noduri", t.continuous_chords ? "tălpi continue, zăbrele articulate" : "toate nodurile articulate"],
    ["Încărcări permanente", `învelitoare ${f2(t.roof_dead_load)} kN/m² · tavan ${f2(t.ceiling_dead_load)} kN/m² · greutate proprie ${f2(a.self_weight, 3)} kN/m`],
    ["Zăpadă / vânt", `${t.auto_snow ? "zăpada din proiect" : "fără zăpadă automată"} · ${t.auto_wind ? "vânt pe toate zonele" : "fără vânt automat"}`],
    ["Legături laterale", `talpa sup. ${t.top_lateral !== null ? `la ${f2(t.top_lateral)} m` : "la noduri"} · talpa inf. ${t.bottom_lateral !== null ? `la ${f2(t.bottom_lateral)} m` : "la noduri"}`],
    ["Limita de săgeată", DEFLECTION_CATEGORIES.find((c) => c.id === t.sls_category)?.label ?? t.sls_category],
  );
  const roles = TRUSS_ROLES.filter((r) => a.bars.some((b) => b.role === r.id));
  s.tables.push({ title: "Secțiuni", head: ["Bare", "Material", "b × h [mm]", "Clasa de serviciu"], rows: roles.map((r) => { const m = t.members[r.id]; return [r.label, m.material, `${m.section.b} × ${m.section.h}`, m.service_class.slice(2)]; }) });
  for (const [title, l] of [["Încărcări suplimentare pe talpa superioară", t.top_loads], ["Încărcări suplimentare pe talpa inferioară", t.bottom_loads]] as const) {
    const lt = loadsTable(title, l, actions);
    if (lt) s.tables.push(lt);
  }
  const order = a.bars.map((b, i) => ({ b, i })).sort((x, y) => TRUSS_ROLES.findIndex((r) => r.id === x.b.role) - TRUSS_ROLES.findIndex((r) => r.id === y.b.role) || Number(x.b.name.replace(/\D/g, "")) - Number(y.b.name.replace(/\D/g, "")));
  s.tables.push({
    title: "Eforturi și utilizarea barelor (înfășurătoare SLU)", wide: true,
    head: ["Bara", "Rol", "L [m]", "N max [kN]", "N min [kN]", "M max [kNm]", "Combinația determinantă", "Utilizare"],
    rows: order.map(({ b }) => [b.name, TRUSS_ROLES.find((r) => r.id === b.role)?.label ?? b.role, f2(b.length), f2(b.n_max), f2(b.n_min), f2(b.m_max), a.combos[b.combo]?.combination.name ?? "", `${Math.round(b.max_utilization * 100)}%`]),
  });
  const sup = (i: 0 | 1) => { const r = a.supports[i]; return [i ? "Dreapta" : "Stânga", `${f2(r.down)} (${r.down_combo})`, `${f2(r.up)} (${r.up_combo})`, f2(r.horizontal)]; };
  s.tables.push({ title: "Reacțiuni de calcul [kN]", head: ["Reazem", "Apăsare", "Ridicare", "Orizontal"], rows: [sup(0), sup(1)] });
  s.figs.push({ kind: "truss", layout: a.layout, a, view: "util" });
  for (const r of roles) {
    const list = a.bars.filter((b) => b.role === r.id);
    const b = list.reduce((w, x) => (x.max_utilization > w.max_utilization ? x : w), list[0]);
    s.blocks.push({
      title: `${r.label} – bara cea mai solicitată: ${b.name}`, info: memberText(t.members[r.id]), util: b.max_utilization,
      lines: [`L = ${f2(b.length)} m · flambaj: ${stabilityText({ ...t.members[r.id], stability: b.stability })}`, `${a.combos[b.combo]?.combination.name ?? ""}, la x = ${f2(b.x)} m: N = ${f2(b.n)} kN · M = ${f2(b.m)} kNm · V = ${f2(b.v)} kN`],
      groups: [{ title: `SLU · ${a.combos[b.combo]?.combination.name ?? ""}`, checks: b.report.checks, report: b.report }], figs: [],
    });
  }
  s.blocks.push({ title: "Săgeata fermei", util: a.sls.max_utilization, lines: [`Talpa inferioară, la x = ${f2(a.sls.x)} m${t.joints?.slip ? ", cu lunecarea în îmbinări (Kser)" : ""}`], groups: [{ title: "SLS", checks: stripLead(a.sls.checks) }], figs: [] });
  for (const g of a.joints ?? []) s.joints.push({ title: g.label.replace(/^nod /i, "Nodul "), description: g.plate ? `F = ${f2(g.force)} kN la ${f2(g.angle, 0)}° · placă multi-cui pe ${f2(g.plate.length, 0)} × ${f2(g.plate.width, 0)} mm din bară, pe ambele fețe` : `F = ${f2(g.force)} kN la ${f2(g.angle, 0)}° · ${g.fasteners} tije (${g.rows} × ${g.per_row})`, spec: g.spec, report: g.report });
  s.combos = a.combos.map((c, i) => ({ name: c.combination.name, util: c.max_utilization, gov: i === a.governing }));
  s.util = a.max_utilization;
  return s;
}

// ---------------- Structuri 3D ----------------

const SUPPORT_DOF = ["ux", "uy", "uz", "rx", "ry", "rz"] as const;
function supportText(su: StructureSpec["supports"][number]) {
  const extra = [
    ...SUPPORT_DOF.flatMap((d, q) => (su[d] && su.k?.[q] != null ? [`k_{${d}} = ${f2(su.k[q]!)} ${q < 3 ? "kN/mm" : "kNm/rad"}`] : [])),
    ...(su.compression_only && su.uz ? ["doar apasă (nu ține la smulgere)"] : []),
  ];
  return [supportKind(su), ...extra].join(" · ");
}
function supportKind(su: StructureSpec["supports"][number]) {
  if (SUPPORT_DOF.every((d) => su[d])) return "încastrare";
  if (su.ux && su.uy && su.uz && !su.rx && !su.ry && !su.rz) return "articulație";
  if (!su.ux && !su.uy && su.uz && !su.rx && !su.ry && !su.rz) return "reazem simplu (doar vertical)";
  return `blocat: ${SUPPORT_DOF.filter((d) => su[d]).join(", ") || "nimic"}`;
}

/** Vântul pe zone, zăpada aglomerată, seismul și stabilitatea structurii, pe rânduri */
function climateData(spec: StructureSpec, a: Structure3dAnalysis): [string, string][] {
  const out: [string, string][] = [];
  const names = (kind: string) => a.actions.slice(a.reactions[0]?.per_action.length ?? a.actions.length).filter((x) => x.kind === kind).map((x) => x.name).join("; ");
  const side = (id: string) => SIDES.find((x) => x.id === id)?.label ?? id;
  const wz = spec.wind_zones, w = names("wind");
  if (wz && w) {
    const k = wz.kind;
    out.push(["Vânt", `pe zone, din patru direcții, ${k.type === "canopy"
      ? `ca pentru copertine (CR 1-1-4, 4.3), obstrucția φ ${k.obstruction === null ? "cea mai defavorabilă" : `= ${f2(k.obstruction)}`}; cu frecarea (0,04) și vântul pe barele descoperite (c_f = 2,0)`
      : `ca pentru construcții închise (CR 1-1-4, 4.2)${k.dominant ? `, goluri dominante pe latura ${side(k.dominant)}: c_pi = 0,9·c_pe` : ""}`}. Cazuri: ${w}`]);
    const over = overhangText(spec, a);
    if (over) out.push(["Vânt sub streașină", `pe fața de jos, presiunea zonei de perete alăturate (CR 1-1-4, 4.2.1(4)), în locul celei interioare; la ridicare, sucțiunea de sub streașină (favorabilă) nu se ia în calcul; lățimi în plan: ${over}`]);
  } else if (a.surfaces.some((x) => x.qp !== null)) out.push(["Vânt", "un c_p dat pe fiecare suprafață, fără zonele CR 1-1-4"]);
  const sn = names("snow");
  if (sn) out.push(["Zăpadă aglomerată", `${sn}${(spec.snow_drift?.obstacles ?? []).map((o, k) => `; latura ${side(o.side)}: h = ${f2(o.h)} m, μ_2 = ${f2(a.snow_drifts[k]?.mu2 ?? 0)}, l_s = ${f2(a.snow_drifts[k]?.l_s ?? 0)} m`).join("")} (CR 1-1-3)`]);
  if (a.seismic) out.push(["Seism", `forțe laterale echivalente: W = ${f2(a.seismic.weight)} kN (G + ψ_2·Q), c = ${f2(a.seismic.coefficient, 3)}, F_b = ${f2(a.seismic.base_shear)} kN, distribuită pe înălțime; 1,0 pe o direcție + 0,3 pe cealaltă, excentricitate accidentală 5% (P100-1)`]);
  if (a.stability) {
    const t = a.stability;
    out.push(["Stabilitate", `ordinul 2 cu înclinarea inițială φ = ${f2(t.phi, 4)} pe ±X și ±Y (EC5 5.4.4), rigidități de calcul E_mean/γ_M; α_cr = ${t.alpha_cr === null ? "> 50" : f2(t.alpha_cr)}${t.combo !== null && t.alpha_cr !== null ? ` (${a.combos[t.combo]?.name ?? ""})` : ""}${t.unstable.length ? `; INSTABILĂ în ${t.unstable.length} combinații` : ""}`]);
  }
  return out;
}

/** Pereții și panourile PAECO desenate în structură; calculul lor e în secțiunile proprii */
function shellTables(p: Project, st: StructureState, a: Structure3dAnalysis | null): Section["tables"] {
  const { walls = [], decks = [] } = st.spec, out: Section["tables"] = [];
  const pct = (u: number | null | undefined) => (u == null ? "—" : `${Math.round(u * 100)}%`);
  if (walls.length) out.push({
    title: "Pereții din model (calculul lor e la „Pereți timberframe”)", wide: true,
    head: ["Peretele", "Tipul", "L × h [m]", "Cota [m]", "Ce reazemă pe el", "Forța din bare în planul lui [kN]", "Utilizare"],
    rows: walls.map((w, k) => {
      const h = a?.walls?.[k]?.h.reduce((x, v) => Math.max(x, Math.abs(v)), 0) ?? 0;
      return [w.name, WALL_KINDS.find((x) => x.id === w.kind)?.label ?? w.kind, `${f2(wallLen(w))} × ${f2(w.height)}`, f2(w.z), loadsOn(p, st, w).join("; ") || "—", h > 0.005 ? f2(h) : "—", pct(wallState(p, w)?.lastUtil)];
    }),
  });
  if (decks.length) out.push({
    title: "Panourile din model", head: ["Panoul", "Tipul", "X × Y [m]", "Cota de reazem [m]", "Utilizare"],
    rows: decks.map((d) => [d.name, DECK_KINDS.find((x) => x.id === d.kind)?.label ?? d.kind, `${f2(Math.abs(d.b[0] - d.a[0]))} × ${f2(Math.abs(d.b[1] - d.a[1]))}`, f2(d.z), pct(deckState(p, d)?.lastUtil)]),
  });
  return out;
}

async function structureSection(p: Project, st: StructureState): Promise<Section> {
  const spec = snap(st.spec);
  const s = empty(st.id, "structure", "Structură 3D", spec.name);
  const actions = actionsOf(p);
  if (!spec.bars.length && hasShell(spec)) {
    s.subtitle = "model din pereți și panouri, fără bare";
    s.figs.push({ kind: "structure", spec, a: null });
    s.tables.push(...shellTables(p, st, null));
    return s;
  }
  const a = await analyzeStructure3d(spec, actions, snap(p.snow), snap(p.wind), seismicSite(p));
  const xs = spec.nodes.map((n) => n.x), ys = spec.nodes.map((n) => n.y), zs = spec.nodes.map((n) => n.z);
  const ext = (v: number[]) => (v.length ? Math.max(...v) - Math.min(...v) : 0);
  s.subtitle = `${spec.nodes.length} noduri · ${spec.bars.length} bare · ${f2(ext(xs))} × ${f2(ext(ys))} m, h = ${f2(ext(zs))} m`;
  s.data.push(
    ["Model", `bare spațiale Timoshenko (12 grade de libertate), calcul elastic ${a.stability ? "de ordinul 2 la SLU și de ordinul 1 la SLS" : "de ordinul 1"}; articulațiile la capete eliberează M_y și M_z; îmbinările semi-rigide cu K_u = 2/3·K_ser la SLU și K_ser la SLS (EC5 2.2.2)`],
    ["Încărcări", `${spec.self_weight ? "greutatea proprie a barelor inclusă" : "fără greutatea proprie a barelor"} · ${spec.surfaces.length} suprafețe de încărcare · ${spec.bar_loads.length} încărcări pe bare · ${spec.node_loads.length} forțe în noduri`],
  );
  const tens = spec.bars.filter((b) => b.tension_only).length;
  if (tens) s.data.push(["Bare doar întinse", `${tens} (ies din lucru când ar fi comprimate; fiecare combinație SLU se calculează separat)`]);
  const comp = spec.bars.filter((b) => b.compression_only).length;
  if (comp) s.data.push(["Bare doar comprimate", `${comp} (ies din lucru când ar fi întinse; fiecare combinație SLU se calculează separat)`]);
  s.data.push(...climateData(spec, a));
  s.tables.push({
    title: "Secțiuni", head: ["Secțiunea", "Alcătuire", "Clasa de serviciu", "Săgeată", "Bare"],
    rows: spec.sections.map((g, i) => [g.name, groupLabel(g), g.member.service_class.slice(2), g.sls ? (DEFLECTION_CATEGORIES.find((c) => c.id === g.sls)?.label ?? g.sls) : "neverificată", String(spec.bars.filter((b) => b.section === i).length)]),
  });
  const spaced = spec.sections.filter((g) => spacedOf(g));
  if (spaced.length) s.tables.push({
    title: "Piese distanțate cu fururi (EC5 Anexa C.3)", head: ["Secțiunea", "Distanța [mm]", "Fururi [mm]", "Interax cel mult [m]", "Prinderea, pe fiecare plan"],
    rows: spaced.map((g) => {
      const q = spacedOf(g)!, pf = q.fasteners;
      return [g.name, String(q.gap), `${q.gap}×${g.member.section.h}, L = ${q.pack}`, f2(q.step), q.joint === "glued" || !pf ? "lipite" : `${pf.rows}×${pf.per_row} ${FASTENER_KINDS.find((k) => k.id === pf.fastener.kind)?.label.toLowerCase()} Ø${pf.fastener.d}${pf.fastener.length ? `×${pf.fastener.length}` : ""}${q.joint === "bolted" ? ", cu conectori" : ""}`];
    }),
  });
  const joined = spec.sections.filter((g) => joinedOf(g));
  if (joined.length) s.tables.push({
    title: "Piese alăturate prinse cu tije (EC5 Anexa C.2 și Anexa B)", head: ["Secțiunea", "Piese", "Tija", "Rânduri pe fiecare plan", "Pasul în lungul barei [mm]"],
    rows: joined.map((g) => {
      const { fastener: f, rows, step } = joinedOf(g)!;
      return [g.name, `${g.pieces}×${g.member.section.b}×${g.member.section.h}`, `${FASTENER_KINDS.find((k) => k.id === f.kind)?.label} Ø${f.d}${f.length ? `×${f.length}` : ""}`, String(rows), f2(step, 0)];
    }),
  });
  s.tables.push({
    title: "Reazeme", head: ["Nod", "x / y / z [m]", "Tip"],
    rows: spec.supports.map((su) => { const n = spec.nodes[su.node]; return [String(su.node + 1), `${f2(n.x)} / ${f2(n.y)} / ${f2(n.z)}`, supportText(su)]; }),
  });
  if (a.surfaces.length) s.tables.push({
    title: "Suprafețe de încărcare", head: ["Suprafața", "A [m²]", "Pantă", "Zăpadă [kN/m²]", "q_p [kN/m²]", "Bare purtătoare"],
    rows: a.surfaces.map((x, k) => [spec.surfaces[k]?.name ?? `S${k + 1}`, f2(x.area), `${f2(x.slope_deg, 1)}°`, x.snow !== null ? f2(x.snow) : "—", x.qp !== null ? f2(x.qp) : "—", x.carriers.map((c) => barName(spec, c)).join(", ") || "—"]),
  });
  const parts = spec.surfaces.flatMap((f, k) => {
    const name = f.name || `S${k + 1}`;
    const at = (r: { x: number; y: number; w: number; h: number }) => `x = ${f2(r.x)}, y = ${f2(r.y)}, ${f2(r.w)} × ${f2(r.h)}`;
    return [
      ...(f.openings ?? []).map((o) => [name, `${o.name || "gol"}${o.glazed ? " (cu fereastră)" : ""}`, at(o), "—"]),
      ...f.loads.flatMap((l) => l.type === "point"
        ? [[name, `forță concentrată · ${actionName(actions, l.action)}`, `x = ${f2(l.x)}, y = ${f2(l.y)}`, `${f2(l.value)} kN`]]
        : l.zone ? [[name, `zonă încărcată · ${actionName(actions, l.action)}`, at(l.zone), l.type === "area" || l.type === "normal" ? `${f2(l.value)} kN/m²` : l.type === "snow" ? `zăpadă × ${f2(l.factor)}` : `c_p = ${f2(l.cp)}`]] : []),
    ];
  });
  if (parts.length) s.tables.push({ title: "Goluri și încărcări locale pe suprafețe", head: ["Suprafața", "Ce este", "Poziția, din colțul de jos [m]", "Valoarea"], rows: parts });
  if (a.assumptions?.length) s.tables.push({
    title: "Ipoteze de calcul", wide: true, head: ["Subiect", "Ce s-a considerat", "Referință"],
    rows: a.assumptions.map((x) => [x.topic, x.text, x.reference ?? "—"]),
  });
  s.tables.push(...shellTables(p, st, a));
  s.figs.push({ kind: "structure", spec, a });
  const order = a.bars.map((b, i) => ({ b, i })).sort((x, y) => Math.max(y.b.max_utilization, y.b.sls_utilization) - Math.max(x.b.max_utilization, x.b.sls_utilization));
  const anyFire = a.bars.some((b) => b.fire);
  s.tables.push({
    title: "Barele, după utilizare", wide: true,
    head: ["Bara", "Secțiunea", "L [m]", "N [kN]", "M_y [kNm]", "M_z [kNm]", "Combinația determinantă", "SLU", "SLS", ...(anyFire ? ["Foc"] : [])],
    rows: order.map(({ b, i }) => [barName(spec, i), spec.sections[spec.bars[i].section]?.name ?? "", f2(b.length), f2(b.forces.n), f2(b.forces.m_y), f2(b.forces.m_z ?? 0), a.combos[b.combo]?.name ?? "", `${Math.round((b.fire ? b.report.max_utilization : b.max_utilization) * 100)}%`, b.sls.length ? `${Math.round(b.sls_utilization * 100)}%` : "—", ...(anyFire ? [b.fire ? `${Math.round(b.fire.max_utilization * 100)}%` : "—"] : [])]),
  });
  const q = ["F_x", "F_y", "F_z", "M_x", "M_y", "M_z"];
  const rng = (r: Structure3dAnalysis["reactions"][number], k: number) => (Math.abs(r.max[k]) < 0.005 && Math.abs(r.min[k]) < 0.005 ? "—" : `${f2(r.min[k])} … ${f2(r.max[k])}`);
  s.tables.push({ title: "Reacțiuni de calcul (înfășurătoarea SLU) [kN, kNm]", wide: true, head: ["Nod", ...q], rows: a.reactions.map((r) => [String(r.node + 1), ...q.map((_, k) => rng(r, k))]) });
  s.tables.push({
    title: "Reacțiuni caracteristice pe acțiuni [kN]", wide: true,
    head: ["Nod", ...actions.map((x) => `${x.name}: F_x / F_y / F_z`)],
    rows: a.reactions.map((r) => [String(r.node + 1), ...actions.map((_, k) => (r.per_action[k] ?? [0, 0, 0]).slice(0, 3).map((v) => f2(v)).join(" / "))]),
  });
  const fired = spec.sections.filter((g) => g.fire);
  if (fired.length) s.data.push(fireData(fired.find((g) => g.fire!.frequent_leading !== false)?.fire ?? fired[0].fire!, `; grupele verificate: ${fired.map((g) => `${g.name} R${f2(g.fire!.minutes, 0)}`).join(", ")}`));
  for (const [g, sec] of spec.sections.entries()) {
    const list = order.filter(({ i }) => spec.bars[i].section === g);
    if (!list.length) continue;
    const { b, i } = list.reduce((w, x) => (x.b.max_utilization > w.b.max_utilization ? x : w), list[0]);
    const bar = spec.bars[i];
    const groups: CheckGroup[] = [{ title: `SLU · ${a.combos[b.combo]?.name ?? ""}`, checks: b.report.checks, report: b.report }];
    if (b.sls.length) groups.push({ title: `SLS · săgeata${b.cantilever ? " (consolă)" : ""}, deschidere ${f2(b.sls_span)} m, la x = ${f2(b.sls_x)} m`, checks: stripLead(b.sls) });
    if (b.fire) groups.push(fireGroup(b.fire.report.charring.minutes, `${a.combos[b.fire.combo]?.name ?? ""}, la x = ${f2(b.fire.x)} m: ${forcesText(b.fire.forces)}`, b.fire.report));
    s.blocks.push({
      title: `${sec.name} – bara cea mai solicitată: ${barName(spec, i)}`, info: `${groupLabel(sec)} · clasa de serviciu ${sec.member.service_class.slice(2)}`,
      util: Math.max(b.max_utilization, b.sls.length ? b.sls_utilization : 0),
      lines: [
        `L = ${f2(b.length)} m · capete: ${bar.hinge_i ? "articulat" : bar.end_i ? "semi-rigid" : "continuu"} / ${bar.hinge_j ? "articulat" : bar.end_j ? "semi-rigid" : "continuu"} · β_y = ${f2(bar.beta_y)}, β_z = ${f2(bar.beta_z)}`,
        `${(a.elements[b.element]?.bars.length ?? 1) > 1 ? `Piesă continuă din ${a.elements[b.element].bars.length} bare, L = ${f2(a.elements[b.element].at.at(-1) ?? b.length)} m · ` : ""}L_{f,y} = ${f2(b.l_y)} m · L_{f,z} = ${f2(b.l_z)} m · ${b.l_ltb === null ? "fără deversare (bară legată)" : `deversare pe ${f2(b.l_ltb)} m`}`,
        `${a.combos[b.combo]?.name ?? ""}, la x = ${f2(b.x)} m: ${forcesText(b.forces)}${b.forces.m_x ? ` · T = ${f2(b.forces.m_x)} kNm` : ""}`,
      ],
      groups, figs: [],
    });
  }
  for (const x of a.panels ?? []) {
    const f = spec.surfaces[x.surface], b = f?.bracing;
    if (!f || !b || x.idle) continue;
    const n = b.panel.fastener;
    s.blocks.push({
      title: `Placa de pe suprafața „${f.name}”`, info: `${b.panel.kind === "osb3" ? "OSB/3" : "placaj"} ${b.panel.t} mm, ${b.sides === 2 ? "ambele fețe" : "o față"}, foi ${f2(b.sheet_b)} × ${f2(b.sheet_h)} m`,
      util: x.utilization,
      lines: [
        `${n.kind === "screw" ? "Șuruburi" : "Cuie"} Ø${f2(n.d, 1)} × ${n.length} mm la ${b.spacing} mm pe marginile foilor`,
        `Rigiditatea la forfecare, cu lunecarea tijelor: (G·t)_{ef} = ${f2(x.gt, 0)} kN/m`,
        `${a.combos[x.combo]?.name ?? ""}: v_{Ed} = ${f2(x.v_ed)} kN/m, v_{Rd} = ${f2(x.v_rd)} kN/m`,
      ],
      groups: [{ title: "SLU · contravântuire", checks: x.checks }], figs: [],
    });
  }
  s.notes.push(...a.warnings);
  s.notes.push("Nodurile și îmbinările structurii se verifică separat (Îmbinări), cu eforturile luate din model.");
  s.util = a.max_utilization;
  return s;
}

// ---------------- Chertare ----------------
async function notchSection(p: Project, js: JointState): Promise<Section> {
  const n = snap(js.notch!);
  const s = empty(js.id, "joint", "Chertare", js.name);
  const actions = n.actions ?? actionsOf(p);
  const r = await analyzeNotch(js.mode === "actions" ? n : { ...n, forces: [] }, js.mode === "actions" ? actions : []);
  const sp = n.spec;
  const [strut, chord] = n.names ?? ["Piesa comprimată", "Piesa care primește"];
  s.subtitle = `${sp.kind === "front" ? "prag frontal" : "prag la călcâi"} · α = ${f2(sp.alpha_deg, 0)}° · t_v = ${f2(sp.t_v, 0)} mm`;
  s.data.push(
    ["Piese", `${strut}: ${sp.strut} · ${chord}: ${sp.chord}, h = ${f2(sp.chord_h, 0)} mm · b = ${f2(sp.b, 0)} mm · clasa de serviciu ${sp.service_class.slice(2)}`],
    ["Geometrie", `α = ${f2(sp.alpha_deg, 1)}° · adâncimea pragului t_v = ${f2(sp.t_v, 0)} mm · lungimea de forfecare l_v = ${f2(sp.l_v, 0)} mm`],
  );
  if (js.mode === "actions") s.tables.push({ title: "Compresiunea caracteristică pe acțiuni", head: ["Acțiune", "N [kN]"], rows: n.forces.slice(0, actions.length).map((f, i) => [actionName(actions, i), f2(f)]) });
  else s.tables.push({ title: "Ipoteze de calcul", head: ["Ipoteza", "Durata", "N [kN]"], rows: n.direct.map((c) => [c.name, durationLabel(c.duration), f2(c.n)]) });
  const groups: CheckGroup[] = [{ title: "Alcătuire", checks: r.geometry }];
  const g = r.governing !== null ? r.cases[r.governing] : null;
  if (g) groups.push({ title: `${g.name} · N = ${f2(g.n)} kN`, checks: g.checks });
  s.blocks.push({ title: `${strut} în ${chord}`, util: r.max_utilization, lines: [], groups, figs: [] });
  s.notes.push(...(n.notes ?? []));
  s.util = r.max_utilization;
  return s;
}

// ---------------- Căprior pe pană ----------------
async function seatSection(p: Project, js: JointState): Promise<Section> {
  const n = snap(js.seat!);
  const s = empty(js.id, "joint", "Căprior pe pană", js.name);
  const actions = n.actions ?? actionsOf(p);
  const own = js.mode === "actions";
  const r = await analyzeSeat(own ? { ...n, direct: [] } : { ...n, forces: [], others: [] }, own ? actions : []);
  const sp = n.spec, g = r.geometry;
  const [rafter, purlin] = n.names ?? ["Căprior", "Pană"];
  s.subtitle = seatText(sp);
  s.data.push(
    ["Piese", `${rafter}: ${sp.rafter.material}, ${f2(sp.rafter.b, 0)} × ${f2(sp.rafter.h, 0)} mm, panta ${f2(sp.slope_deg, 1)}° · ${purlin}: ${sp.purlin.material}, ${f2(sp.purlin.b, 0)} × ${f2(sp.purlin.h, 0)} mm · clasa de serviciu ${sp.service_class.slice(2)}`],
    ["Rezemarea", `${SEAT_POSITIONS.find((x) => x.id === sp.position)!.label} · ${g.depth >= 0.5 ? `crestătură t = ${f2(g.depth, 0)} mm` : "fără crestătură"}, lungimea de rezemare s = ${f2(g.seat, 0)} mm`],
    ["Șuruburi", `${sp.count} × ${sp.fastener.eta_screw ?? "șurub pentru lemn"} Ø${sp.fastener.d} × ${f2(sp.fastener.length, 0)} mm${sp.fastener.predrilled ? ", cu gaură pregătită" : ""}, ${sp.tilt_deg ? `înclinate cu ${f2(sp.tilt_deg, 0)}° față de verticală` : "verticale"} · ${f2(g.l_rafter, 0)} mm în căprior, ${f2(g.l_purlin, 0)} mm în pană`],
  );
  if (sp.anchor) s.data.push(["Plăcuțe-ancoră", `2 × ${sp.anchor.model} (${sp.anchor.length} mm, ${sp.anchor.nails} cuie cu profil 4×40 pe plăcuță), câte una pe fiecare față a căpriorului · ${sp.anchor.eta} · duc ridicarea din vânt, împingerea rămâne în șurub`]);
  s.figs.push({ kind: "seat", spec: sp, geometry: g });
  const row = (x: { fv: number; fh: number; fl: number }) => [f2(x.fv), f2(x.fh), f2(x.fl)];
  if (own) s.tables.push({ title: "Forțele căpriorului pe pană, caracteristice, pe acțiuni", head: ["Acțiune", "F_v [kN]", "F_h [kN]", "F_l [kN]"], rows: n.forces.slice(0, actions.length).map((f, i) => [actionName(actions, i), ...row(f)]) });
  else s.tables.push({ title: "Ipoteze de calcul", head: ["Ipoteza", "Durata", "F_v [kN]", "F_h [kN]", "F_l [kN]"], rows: n.direct.map((c) => [c.name, durationLabel(c.duration), ...row(c)]) });
  const groups: CheckGroup[] = [{ title: "Alcătuire", checks: r.layout }];
  const c = r.governing !== null ? r.cases[r.governing] : null;
  if (c) groups.push({ title: `${c.name} · F_v = ${f2(c.fv)} kN, F_h = ${f2(c.fh)} kN`, checks: c.checks });
  s.blocks.push({ title: `${rafter} pe ${purlin}`, util: r.max_utilization, lines: [], groups, figs: [] });
  s.notes.push("F_v apasă pe pană (+), F_h împinge spre streașină (+), F_l e în lungul penei.", ...(n.notes ?? []), ...r.notes);
  s.util = r.max_utilization;
  return s;
}

// ---------------- Îmbinări independente ----------------
export function jointSpecText(spec: JointSpec): [string, string][] {
  const fk = FASTENER_KINDS.find((k) => k.id === spec.fastener.kind)?.label ?? spec.fastener.kind;
  const jt = JOINT_TYPES.find((k) => k.id === spec.joint.kind)?.label ?? spec.joint.kind;
  const out: [string, string][] = [
    ["Tip", jt + ("plate_t" in spec.joint ? `, placă t = ${spec.joint.plate_t} mm` : "")],
    ["Tije", `${fk} Ø${spec.fastener.d}${spec.fastener.length ? ` × ${spec.fastener.length}` : ""} mm, f_u = ${spec.fastener.f_u} N/mm²${spec.fastener.predrilled ? ", găuri pregătite" : ""}`],
    ["Dispunere", `${spec.rows} rânduri × ${spec.per_row} tije · a1 = ${spec.a1} · a2 = ${spec.a2} · a3 = ${spec.a3} mm${spec.both_faces ? " · pe ambele fețe" : ""}`],
    ["Piesa 1", `${spec.member1.material} · t = ${spec.member1.t} mm · h = ${spec.member1.h} mm`],
  ];
  if (spec.member2) out.push(["Piesa 2", `${spec.member2.material} · t = ${spec.member2.t} mm · h = ${spec.member2.h} mm · unghi ${spec.angle_deg}°`]);
  return out;
}

async function connectorSection(p: Project, js: JointState): Promise<Section> {
  const c = js.connector!;
  const s = empty(js.id, "joint", "Conector", js.name);
  const actions = actionsOf(p);
  const spec = snap(c.spec);
  const r = await analyzeConnector(spec, actions, snap(c.forces).slice(0, actions.length), []);
  s.subtitle = `${r.title}${spec.eta ? ` · ${spec.eta}` : ""}`;
  s.data.push(
    ["Laturi", spec.flanges.map((f) => `${f.name}: ${f.count} × Ø${f.fastener.d}×${f.fastener.length} în ${f.member.material}`).join(" · ")],
    ["Tablă", `${spec.plate_t} mm · ${spec.count} ${spec.count === 1 ? "conector" : "conectori"}`],
    ["Clasa de serviciu", spec.service_class.slice(2)],
  );
  s.tables.push({ title: "Capacități caracteristice (pe conector)", head: ["Direcția", "R_k [kN]", "R_{k,oțel} [kN]", "Sursa"], rows: r.directions.map((d) => [d.direction, f2(d.r_k), d.r_k_steel !== null ? f2(d.r_k_steel) : "—", d.declared ? "ETA" : d.r_k > 0 ? "estimare din cuie (EC5 8.9)" : "lipsește"]) });
  s.tables.push({ title: "Forțe caracteristice pe acțiuni", head: ["Acțiune", ...spec.capacities.map((d) => `${d.direction} [kN]`)], rows: c.forces.slice(0, actions.length).map((f, i) => [actionName(actions, i), ...f.map((x) => f2(x))]) });
  const g = r.governing !== null ? r.cases[r.governing] : null;
  if (g) s.blocks.push({ title: js.name, util: r.max_utilization, lines: [], groups: [{ title: `SLU · ${g.name}`, checks: g.checks }], figs: [] });
  s.notes.push(...r.notes);
  s.util = r.max_utilization;
  return s;
}

async function nodeSection(p: Project, js: JointState): Promise<Section> {
  const ns = js.node!;
  const s = empty(js.id, "joint", "Nod", js.name);
  const spec = snap(ns.spec);
  const actions = ns.actions ? plainActions(ns.actions) : actionsOf(p);
  const r = js.mode === "actions"
    ? await analyzeNode(spec, actions, snap(ns.forces).slice(0, actions.length), [], snap(ns.others))
    : await analyzeNode(spec, [], [], snap(ns.direct));
  s.subtitle = `${spec.members.length} piese · ${r.bolts.length} tije${spec.plate ? ` · ${plateText(spec.plate)}` : ""}`;
  for (const m of spec.members) {
    const g = m.group;
    s.data.push([m.name, `${m.material} ${memberSize(m)} mm · ${m.angle_deg}°${m.continuous ? " · continuă" : ""}${g ? (spec.plate?.perforated && g.link.kind === "plate" ? ` · ${r.bolts.filter((b) => b.member === spec.members.indexOf(m)).length} tije Ø${g.fastener.d}×${g.fastener.length} pe față, în găurile plăcuței` : ` · ${g.rows}×${g.per_row} tije Ø${g.fastener.d}, a1 = ${g.a1}, a2 = ${g.a2}, a3 = ${g.a3} mm`) : ""}`]);
  }
  if (spec.plate) s.data.push(["Placa", `${plateText(spec.plate)} · fy ${spec.plate.f_y} / fu ${spec.plate.f_u} N/mm² · ${spec.plate.outline.length ? `contur dat (${spec.plate.outline.length} colțuri)` : r.perforated ? `centrul la (${f2(r.perforated.cx, 0)}; ${f2(r.perforated.cy, 0)}) mm de nod, lungimea la ${f2(r.perforated.angle_deg, 0)}°` : "contur automat"}${spec.plate.fe ? ` · elemente finite (CST, stare plană de tensiune${r.plate_mesh ? `, ${r.plate_mesh.tris.length} triunghiuri, ochi ${Math.round(r.plate_mesh.h * 10) / 10} mm` : ""})` : " · corp rigid"}`]);
  s.data.push(["Clasa de serviciu", spec.service_class.slice(2)], ["Reazem", spec.members[spec.bearing]?.name ?? ""]);
  if (spec.rest) s.data.push(["Contact", `grinda stă pe ${spec.members[spec.rest.post]?.name ?? "stâlp"}: apăsarea trece direct, tijele duc forța orizontală, momentul și ridicarea`]);
  for (const m of spec.members) {
    const f = m.continuous ? null : m.fit, on = f ? spec.members[f.on]?.name ?? "" : "";
    if (f) s.data.push([`Capătul: ${m.name}`, `${f.t_v > 0 ? `chertat în ${on}, ${f.step === "heel" ? "prag la călcâi" : "prag frontal"}, t_v = ${f.t_v} mm` : `tăiat la fața piesei ${on}, fără spațiu`}${f.contact ? " · apăsarea trece prin contact" : " · tijele duc tot"}`]);
  }
  const g = r.governing !== null ? r.cases[r.governing] : null;
  if (g) {
    s.tables.push({ title: `Forțele pe tije · ${g.name}`, head: ["Piesa", "F [kN]", "α [°]", "F_{v,Rd} [kN]", "Utilizare"], rows: g.bolts.map((b, i) => [spec.members[r.bolts[i].member]?.name ?? "", f2(b.f_abs), f2(b.alpha1, 0), f2(b.rd), `${Math.round(b.utilization * 100)}%${b.plastic ? " (plastic)" : ""}`]) });
    s.blocks.push({
      title: js.name, util: r.max_utilization, lines: [`Reazem: N = ${f2(g.reaction.n)} kN, V = ${f2(g.reaction.v)} kN, M = ${f2(g.reaction.m)} kNm`],
      groups: [{ title: "Alcătuire", checks: r.geometry }, ...g.members.filter((m) => m.checks.length).map((m) => ({ title: `${m.name} · ${g.name}`, checks: m.checks })), ...(g.plate.length ? [{ title: `Placa · ${g.name}`, checks: g.plate }] : [])],
      figs: [],
    });
  }
  s.notes.push(...r.notes);
  s.util = r.max_utilization;
  return s;
}

function anchorsText(a: Anchors): string {
  const d = a.design;
  return d
    ? `${a.label} · ${d.kind === "bonded" ? "chimică" : "mecanică"} · hef ${d.h_ef} mm · fuk ${d.f_uk} · ${d.cracked ? "beton fisurat" : "nefisurat"} · γinst ${d.gamma_inst} · fck ${a.f_ck} (calcul SR EN 1992-4)${a.concrete && (a.concrete.h > 0 || a.concrete.edges.some((e) => e > 0)) ? ` · beton h ${a.concrete.h || "masiv"}, margini x− ${a.concrete.edges[0] || "—"} / x+ ${a.concrete.edges[1] || "—"} / y− ${a.concrete.edges[2] || "—"} / y+ ${a.concrete.edges[3] || "—"} mm` : ""}`
    : `${a.label} · NRd ${a.n_rd} kN, VRd ${a.v_rd} kN (ETA) · fck ${a.f_ck}`;
}

async function assemblySection(p: Project, js: JointState): Promise<Section> {
  const as = js.assembly!;
  const s = empty(js.id, "joint", "Piesă metalică", js.name);
  const spec = snap(as.spec);
  const actions = as.actions ? plainActions(as.actions) : actionsOf(p);
  const r = js.mode === "actions"
    ? await analyzeAssembly(spec, actions, snap(as.forces).slice(0, actions.length), [])
    : await analyzeAssembly(spec, [], [], snap(as.direct));
  s.subtitle = `${spec.plates.length} plăci · ${spec.groups.reduce((n, g) => n + g.points.length, 0)} tije${spec.anchors ? ` · ${spec.anchors.positions.length} × ${spec.anchors.label}` : ""} · ${f2(r.mass, 1)} kg oțel`;
  for (const m of spec.members) s.data.push([m.name, `${m.material} ${m.b}×${m.h} mm · axa (${m.axis.join("; ")})`]);
  s.data.push(["Oțel", `fy ${spec.f_y} / fu ${spec.f_u} N/mm²`]);
  spec.groups.forEach((g, i) => s.data.push([`Tije ${i + 1}`, `${g.points.length} × Ø${g.fastener.d}×${g.fastener.length} prin ${spec.plates[g.plate]?.name ?? "?"} în ${spec.members[g.member]?.name ?? "?"} · ${g.layout.kind === "single" ? "o tăietură" : g.layout.kind === "through" ? `prin tot și prin ${spec.plates[g.layout.plate2]?.name ?? "?"}` : "placă în fantă"}`]));
  s.data.push(["Clasa de serviciu", spec.service_class.slice(2)]);
  if (spec.anchors) s.data.push(["Ancore", `${anchorsText(spec.anchors)} · sub ${spec.plates[spec.anchor_plate]?.name ?? "?"}`]);
  s.tables.push({ title: "Plăci", head: ["Placa", "Sudată pe", "Sudura a [mm]"], rows: spec.plates.map((pl) => [r.items[spec.plates.indexOf(pl)]?.label ?? pl.name, pl.parent === null ? "—" : spec.plates[pl.parent]?.name ?? "?", pl.parent === null ? "—" : String(pl.weld_a)]) });
  const g = r.governing !== null ? r.cases[r.governing] : null;
  if (g) {
    s.tables.push({ title: `Forțele pe tije · ${g.name}`, head: ["Tija", "Grupul", "F_{lat} [kN]", "F_{ax} [kN]", "α [°]", "F_{v,Rd} [kN]", "Utilizare"], rows: g.fasteners.map((f, i) => [String(i + 1), String(f.group + 1), f2(f.f_lat), f2(f.f_ax), f2(f.alpha, 0), f2(f.rd), `${Math.round(f.utilization * 100)}%${f.plastic ? " (plastic)" : ""}`]) });
    s.blocks.push({ title: js.name, util: r.max_utilization, lines: [`Reacțiunea: F = (${g.reaction.slice(0, 3).map((x) => f2(x)).join("; ")}) kN, M = (${g.reaction.slice(3).map((x) => f2(x)).join("; ")}) kNm`], groups: [{ title: "Alcătuire", checks: r.geometry }, ...g.groups.filter(([, c]) => c.length).map(([t, c]) => ({ title: `${t} · ${g.name}`, checks: c }))], figs: [] });
  }
  s.notes.push(...r.notes);
  s.util = r.max_utilization;
  return s;
}

async function shoeSection(p: Project, js: JointState): Promise<Section> {
  const ss = js.shoe!;
  const s = empty(js.id, "joint", "Papuc metalic", js.name);
  const spec = snap(ss.spec);
  const actions = ss.actions ? plainActions(ss.actions) : actionsOf(p);
  const r = js.mode === "actions"
    ? await analyzeShoe(spec, actions, snap(ss.forces).slice(0, actions.length), [])
    : await analyzeShoe(spec, [], [], snap(ss.direct));
  const m = spec.member;
  s.subtitle = `plăci laterale ${spec.side.t} mm · placă de bază ${spec.base.t} mm${spec.anchors ? ` · ${spec.anchors.positions.length} × ${spec.anchors.label}` : ""}`;
  s.data.push(
    ["Piesa", `${m.material} ${m.b}×${m.h} mm · înclinată ${m.angle_deg}° față de verticală`],
    ["Plăci laterale", `2 × ${spec.side.t} × ${spec.side.height} × ${spec.side.length} mm`],
    ["Placa de bază", `${spec.base.t} × ${spec.base.length} × ${spec.base.width} mm`],
    ["Oțel / sudură", `fy ${spec.f_y} / fu ${spec.f_u} N/mm² · a = ${spec.weld_a} mm`],
    ...spec.groups.map((g, i) => [`Tije ${i + 1}`, `${g.rows}×${g.per_row} Ø${g.fastener.d}×${g.fastener.length} · ${g.plate_position === "outer_both" ? "prin tot" : "din fiecare față"} · a1 = ${g.a1}, a2 = ${g.a2}, a3 = ${g.a3} mm`] as [string, string]),
    ["Clasa de serviciu", spec.service_class.slice(2)],
  );
  if (spec.anchors) s.data.push(["Ancore", anchorsText(spec.anchors)]);
  s.tables.push({ title: "Extras plăci", head: ["Piesa", "Buc."], rows: r.items.map((it) => [it.label, String(it.count)]) });
  const g = r.governing !== null ? r.cases[r.governing] : null;
  if (g) s.blocks.push({ title: js.name, util: r.max_utilization, lines: [`Contact pe placa de bază: ${f2(g.contact)} kN`], groups: [{ title: "Alcătuire", checks: r.geometry }, ...g.groups.filter(([, c]) => c.length).map(([t, c]) => ({ title: `${t} · ${g.name}`, checks: c }))], figs: [] });
  s.notes.push(...r.notes);
  s.util = r.max_utilization;
  return s;
}

async function foundationSection(p: Project, js: JointState): Promise<Section> {
  const fs = js.foundation!, f = fs.footing;
  const s = empty(js.id, "joint", "Fundație", js.name);
  const r = await analyzeFoundation(p, fs);
  const strip = f.kind === "strip";
  s.subtitle = strip ? `talpă continuă B = ${f2(f.b)} m · h = ${f2(f.h)} m` : `talpă izolată ${f2(f.b)} × ${f2(f.l)} m · h = ${f2(f.h)} m`;
  s.data.push(
    ["Talpa", `${strip ? `B = ${f2(f.b)} m, pe metru de perete` : `${f2(f.b)} × ${f2(f.l)} m`} · h = ${f2(f.h)} m · beton ${f2(f.gamma_c, 0)} kN/m³ · greutate ${f2(r.footing.weight)} kN${strip ? "/m" : ""}`],
    ["Poziția încărcării", `la ${f2(f.offset_x)}${strip ? "" : ` / ${f2(f.offset_y)}`} m de centrul tălpii`],
    ["Terenul", `p_{conv} = ${f2(f.p_conv, 0)} kPa · limite ${f2(f.limits.mean)} / ${f2(f.limits.one_way)} / ${f2(f.limits.two_way)} · p_{conv} (+${f2(f.limits.seismic_bonus)} în gruparea seismică) · frecare μ = ${f2(f.mu)}${(f.gamma_mu ?? 1) !== 1 ? `, γ_μ = ${f2(f.gamma_mu ?? 1)}` : ""}`],
  );
  if (fs.anchors) s.data.push(["Ancore", anchorsText(fs.anchors)]);
  if (fs.source) s.data.push(["Reacțiuni", `din ${fs.source.label}`]);
  const u = strip ? "/m" : "";
  if (fs.mode === "actions") {
    const actions = foundationActions(p, fs);
    s.tables.push({ title: "Reacțiuni caracteristice pe acțiuni", head: ["Acțiune", `N [kN${u}]`, `H_x [kN${u}]`, `H_y [kN${u}]`, `M_x [kNm${u}]`, `M_y [kNm${u}]`], rows: fs.forces.slice(0, actions.length).map((c, i) => [actionName(actions, i), f2(c.n), f2(c.hx), f2(c.hy), f2(c.mx), f2(c.my)]) });
  } else {
    s.tables.push({ title: "Ipoteze de calcul", head: ["Ipoteza", "Seism", `N [kN${u}]`, `H_x [kN${u}]`, `H_y [kN${u}]`, `M_x [kNm${u}]`, `M_y [kNm${u}]`], rows: fs.direct.map((c) => [c.name, c.seismic ? "da" : "nu", f2(c.n), f2(c.hx), f2(c.hy), f2(c.mx), f2(c.my)]) });
  }
  const g = r.footing.governing !== null ? r.footing.cases[r.footing.governing] : null;
  if (g) s.blocks.push({ title: "Talpa pe teren", util: r.footing.max_utilization, lines: [`Ipoteza hotărâtoare: ${g.name} · N = ${f2(g.n_total)} kN${u} cu greutatea tălpii · e_x = ${f2(g.e_x, 3)} m, e_y = ${f2(g.e_y, 3)} m · talpă activă ${f2(g.active * 100, 0)}%`], groups: [{ title: g.name, checks: g.checks }], figs: [] });
  const a = r.anchors, ga = a && a.governing !== null ? a.cases[a.governing] : null;
  if (a && ga) s.blocks.push({ title: "Ancore în beton", util: a.max_utilization, lines: [`Ipoteza hotărâtoare: ${ga.name} · întinderea cea mai mare pe o ancoră ${f2(Math.max(0, ...ga.tensions))} kN`], groups: [{ title: ga.name, checks: ga.checks }], figs: [] });
  s.notes.push(...r.footing.notes, ...(a?.notes ?? []));
  s.util = r.max_utilization;
  return s;
}

async function jointSection(p: Project, js: JointState): Promise<Section> {
  if (js.foundation) return foundationSection(p, js);
  if (js.notch) return notchSection(p, js);
  if (js.seat) return seatSection(p, js);
  if (js.node) return nodeSection(p, js);
  if (js.shoe) return shoeSection(p, js);
  if (js.assembly) return assemblySection(p, js);
  if (js.connector) return connectorSection(p, js);
  const s = empty(js.id, "joint", "Îmbinare", js.name);
  const spec = snap(js.spec);
  const actions = actionsOf(p);
  const r = js.mode === "actions"
    ? await analyzeJoint(spec, actions, snap(js.forces).slice(0, actions.length), [])
    : await analyzeJoint(spec, [], [], snap(js.direct));
  s.subtitle = r.title;
  s.data.push(...jointSpecText(spec), ["Clasa de serviciu", spec.service_class.slice(2)]);
  if (js.mode === "actions") {
    s.tables.push({ title: "Eforturi caracteristice pe acțiuni", head: ["Acțiune", "N [kN]", "V [kN]", "M [kNm]", "F_{ax} [kN]"], rows: js.forces.slice(0, actions.length).map((f, i) => [actionName(actions, i), f2(f.n), f2(f.v), f2(f.m), f2(f.f_ax)]) });
  } else {
    s.tables.push({ title: "Ipoteze de calcul", head: ["Ipoteza", "Durata", "N [kN]", "V [kN]", "M [kNm]", "F_{ax} [kN]"], rows: js.direct.map((c) => [c.name, durationLabel(c.duration), f2(c.n), f2(c.v), f2(c.m), f2(c.f_ax)]) });
  }
  s.joints.push({ title: js.name, spec, report: r });
  s.util = r.max_utilization;
  return s;
}

// ---------------- Planșee ----------------
async function floorSection(p: Project, fs: FloorState): Promise<Section> {
  const f = snap(fs.floor);
  const s = empty(fs.id, "floor", "Planșeu", f.name);
  const a = await analyzeFloor(floorAnalysisInput(p, fs));
  const panel = f.kind === "panel";
  s.subtitle = `${panel ? "panou PAECO cu cadru dublu" : "dulapi"} · L = ${f.spans.map((x) => f2(x)).join(" + ")} m · interax ${f2(f.spacing)} m`;
  s.data.push(["Grindă", `${panel ? "fața de jos: " : ""}${memberText(f.joist)}`]);
  if (f.kind === "panel") s.data.push(["Fața de sus", `${memberText(f.top)} · câte ${f.per_face} piese pe față la îmbinarea modulelor; ${f.girder ? girderText(f.girder) : "fețele au aceeași săgeată, fără conlucrare, încărcarea împărțită după EI; miezul de paie nu se ia în calcul"}`]);
  s.data.push(["Încărcări", f.loads.map((l) => `${actionName(p.actions, l.action)} ${f2(l.value)} kN/m²`).join(" · ") + " (+ greutatea grinzilor)"]);
  if (f.kind === "joists" && f.deck && a.deck) {
    const d = a.deck;
    s.data.push(["Placă compusă", `OSB/3 ${f2(f.deck.t, 0)} mm prinsă cu ${f.deck.rows > 1 ? `${f.deck.rows} rânduri de ` : ""}tije ⌀${f2(f.deck.fastener.d, 1)}×${f2(f.deck.fastener.length, 0)} la ${f.deck.spacing_max ? `${f2(f.deck.spacing, 0)} mm la reazeme … ${f2(f.deck.spacing_max, 0)} mm la mijloc` : `${f2(f.deck.spacing, 0)} mm`} · b_ef = ${f2(d.b_ef, 0)} mm · K_ser = ${f2(d.k_ser, 0)} N/mm · γ₁ = ${f2(d.sls_inst.gamma[0])} · (EI)_ef = ${f2(d.sls_inst.ei_ef / 1e9, 0)} kNm² (dulapul singur ${f2(d.ei_joist / 1e9, 0)} kNm²)`]);
  }
  for (const g of a.groups) {
    const ga = g.analysis;
    if (ga.panel) {
      s.blocks.push(beamBlock(g.name, null, ga, false));
      continue;
    }
    const c = ga.governing !== null ? ga.combos[ga.governing] : null;
    s.blocks.push({
      title: g.name, util: ga.max_utilization,
      lines: [`${g.pieces > 1 ? `${g.pieces} piese pe interax, ` : ""}preia ${f2(g.share * 100, 0)}% din încărcare`],
      groups: [
        ...(c ? [{ title: `SLU · ${c.combination.name}`, checks: c.report.checks, report: c.report }] : []),
        { title: "SLS · săgeți", checks: ga.sls.flatMap((x) => x.checks) },
      ], figs: [],
    });
  }
  if (a.vibration) {
    const v = a.vibration;
    s.blocks.push({
      title: "Vibrații – EC5 7.3.3", util: v.checks.reduce((m, c) => Math.max(m, c.utilization), 0),
      lines: [`m = ${f2(v.mass, 0)} kg/m² · (EI)_l = ${f2(v.ei_l / 1000, 0)} kNm²/m · f₁ = ${f2(v.f1, 1)} Hz${v.f1_plate ? ` (placă ortotropă rezemată pe contur, fără torsiune: f₁₁ = ${f2(v.f1_plate, 1)} Hz, ${v.n40_plate} moduri sub 40 Hz)` : ""} · w/F = ${f2(v.w)} mm/kN (k_dist = ${f2(v.k_dist)})`],
      groups: [{ title: "Vibrații", checks: v.checks }], figs: [],
    });
  }
  if (a.diaphragm) {
    const d = a.diaphragm;
    s.blocks.push({
      title: "Diafragmă orizontală – EC5 9.2.3.2", util: d.max_utilization,
      lines: [`q_d = ${f2(d.q_ed)} kN/m (${d.combination}) · v = q·ℓ/(2·b) = ${f2(d.v_ed)} kN/m · v_Rd = ${f2(d.v_rd)} kN/m · N = q·ℓ²/(8·b) = ${f2(d.chord_n)} kN în grinzile de margine · ${f2(d.reaction)} kN pe fiecare perete de capăt`, ...d.notes],
      groups: [{ title: "Diafragmă", checks: d.checks }], figs: [],
    });
  }
  s.tables.push({ title: "Reacțiuni caracteristice pe reazeme [kN/m]", head: ["Acțiune", "stânga", "dreapta"], rows: a.reactions.map((r) => [r.action.name, f2(r.left), f2(r.right)]) });
  s.notes.push(...a.notes);
  s.util = a.max_utilization;
  return s;
}

// ---------------- Pereți ----------------
async function wallSection(p: Project, ws: WallState): Promise<Section> {
  const w = snap(ws.wall);
  const s = empty(ws.id, "wall", "Perete", w.name);
  const actions = actionsOf(p);
  const site = { actions, snow: snap(p.snow), wind: snap(p.wind) };
  const source = wallSourceInput(p, ws.source);
  const a = await analyzeWall({ ...w, source, floor: wallFloorInput(p, ws.floor), floors: wallFloorsInput(p, ws.floors), ...site });
  const dbl = w.frame?.kind === "double";
  s.subtitle = `${dbl ? "panouri PAECO (module cu cadru dublu)" : ws.group === "paeco" ? "perete de compartimentare (dulapi, fără plăci)" : "perete timberframe"} · L = ${f2(w.length)} m · h = ${f2(w.height)} m`;
  s.data.push(
    ["Geometrie", `L = ${f2(w.length)} m · h = ${f2(w.height)} m · montanți la ${f2(w.stud_spacing, 3)} m · ${w.end_studs} montanți la capete`],
    dbl && w.frame?.kind === "double"
      ? ["Alcătuire", `module cu cadru dublu, grosime ${w.frame.thickness} mm, ${w.frame.studs_per_face} montanți pe față la îmbinări; miezul de paie și tencuiala nu se iau în calcul`]
      : ["Placare", `${w.sheathing.panel.kind === "osb3" ? "OSB/3" : "placaj"} ${w.sheathing.panel.t} mm pe ${w.sheathing.sides} ${w.sheathing.sides === 1 ? "față" : "fețe"} · ${FASTENER_KINDS.find((k) => k.id === w.sheathing.panel.fastener.kind)?.label} Ø${w.sheathing.panel.fastener.d} la ${w.sheathing.spacing} mm`],
    ["Rigidizări", w.nogging_spacing ? `${dbl ? "rigle pe fețe " : ""}la ${f2(w.nogging_spacing)} m` : "fără (axa slabă blocată de placare)"],
  );
  if (dbl) {
    const fl = w.face_links, ls = a.linked_studs;
    s.data.push(["Legături între fețe", fl && ls
      ? `șipci ${fl.member.section.b}×${fl.member.section.h} la ${f2(ls.spacing)} m, ${fl.count} ${FASTENER_KINDS.find((k) => k.id === fl.fastener.kind)?.label ?? ""} Ø${fl.fastener.d}×${fl.fastener.length} la fiecare capăt · grindă Vierendeel pe grosime: EI_ef = ${f2(ls.model.ei_eff, 0)} kNm² (fețe separate ${f2(ls.model.ei_separate, 0)}) · flambaj ⊥ perete pe ${f2(ls.l_ef)} m (${ls.braced ? "fețe ținute la fiecare șipcă" : `λ_ef = ${f2(ls.lambda_ef, 0)}, EC5 C.2.1`})`
      : "nu se iau în calcul (fețe independente)"]);
  }
  s.data.push(
    ["Încărcări", `greutate proprie ${f2(w.dead_load)} kN/m² · excentricitate ${w.eccentricity} mm · ${w.auto_wind ? "vânt din proiect" : "fără vânt"}`],
  );
  if (a.source) s.data.push(["Reazemă", `${a.source.label}${a.source.spacing > 0 ? ` (interax ${f2(a.source.spacing)} m)` : ""}`]);
  if (w.openings.length) s.data.push(["Goluri", w.openings.map((o) => `${f2(o.width)} × ${f2(o.height - (o.sill ?? 0))} m la x = ${f2(o.x)} m${o.sill ? `, parapet ${f2(o.sill)} m` : ""}`).join(" · ")]);
  const mem = w.members;
  s.tables.push({ title: "Secțiuni", head: ["Element", "Material", "b × h [mm]", "Clasa de serviciu"], rows: ([["Montant", mem.stud], ["Talpă superioară", mem.top_plate], ["Talpă inferioară", mem.bottom_plate], ["Buiandrug", mem.lintel]] as const).map(([n, m]) => [n, m.material, `${m.section.b} × ${m.section.h}`, m.service_class.slice(2)]) });
  if (a.loads.length) s.tables.push({ title: "Încărcări caracteristice pe acțiuni", head: ["Acțiune", "q sus [kN/m]", "q ridicare [kN/m]", "w ⊥ perete [kN/m²]", "H [kN/m]", "planșeu la față [kN/m]"], rows: a.loads.map((l, i) => [actionName(a.actions, i), f2(l.q_top), f2(l.q_top_uplift), f2(l.w), f2(l.h), f2(l.q_face ?? 0)]) });
  s.figs.push({ kind: "wall", wall: w, a });
  for (const m of a.members) s.blocks.push({ title: m.name, util: m.max_utilization, lines: [m.description, `${m.combination}${m.x ? `, x = ${f2(m.x)} m` : ""}: ${forcesText(m.forces)}`], groups: [{ title: `SLU · ${m.combination}`, checks: m.report.checks, report: m.report }], figs: [] });
  for (const b of a.bearings) s.blocks.push({ title: b.name, util: b.result.max_utilization, lines: [`F = ${f2(b.result.force_d)} kN (${b.result.combination})`], groups: [{ title: "Strivire ⊥ fibre", checks: b.result.report.checks, report: b.result.report }], figs: [] });
  for (const l of a.lintels) {
    s.blocks.push({
      title: l.name, info: memberText(mem.lintel), util: l.max_utilization, lines: [`L = ${f2(l.span)} m · q pe acțiuni: ${l.q_per_action.map((q, i) => `${actionName(a.actions, i)} ${f2(q)} kN/m`).join(" · ")}`],
      groups: [
        { title: `SLU · ${l.uls.combination}`, checks: l.uls.report.checks, report: l.uls.report },
        { title: `${l.bearing.name} · ${l.bearing.combination}`, checks: l.bearing.report.checks, report: l.bearing.report },
        { title: "SLS · săgeată", checks: stripLead(l.sls) },
      ], figs: [],
    });
  }
  for (const vr of a.vierendeels ?? []) {
    const r = vr.result;
    s.blocks.push({
      title: `${vr.name} · nodul montant–talpă`, util: r.joint.max_utilization,
      lines: [
        `L = ${f2(r.span)} m · ${r.panels} câmpuri · ${(r.rows ?? 1) > 1 ? `${r.rows} rânduri de module suprapuse, ` : ""}distanța dintre tălpile extreme ${f2(r.depth)} m${r.k_r ? ` · k_r = ${f2(r.k_r, 0)} kNm/rad` : ""}`,
        `Nodul cel mai solicitat (${r.joint.combination}): M = ${f2(r.joint.m)} kNm, N = ${f2(r.joint.n)} kN, V = ${f2(r.joint.v)} kN`,
        `Săgeata instantanee pe acțiuni: ${r.deflection.map((w, i) => `${actionName(a.actions, i)} ${f2(w, 1)} mm`).join(" · ")}`,
        ...(r.diagonals ? [`Diagonale în câmpuri: ${r.diagonals.description}; N_Ed = ${f2(r.diagonals.forces.n)} kN (${r.diagonals.combination})`] : []),
      ],
      groups: r.joint.checks.length ? [{ title: "Șuruburile nodului", checks: r.joint.checks }] : [], figs: [],
    });
  }
  if (a.racking) {
    const r = a.racking;
    s.blocks.push({
      title: "Diafragma (șaiba) peretelui – EC5 9.2.4.2 metoda A", util: r.max_utilization,
      lines: [
        `Presiunea pe fațadă ${f2(r.facade_pressure)} kN/m² → F = ${f2(r.facade_force)} kN · ${r.combination}`,
        `Tija: F_{v,Rk} = ${f2(r.fastener.f_v_rk)} kN · F_{f,Rd} = ${f2(r.f_f_rd)} kN · F_{v,Ed} = ${f2(r.f_v_ed)} kN ≤ F_{v,Rd} = ${f2(r.f_v_rd)} kN`,
        ...r.segments.map((g, i) => `Panoul plin ${i + 1}: x = ${f2(g.x1)}–${f2(g.x2)} m · Σ b·c = ${f2(g.sum_bc)} m · F_{v,Ed} = ${f2(g.f_v_ed)} kN · F_{t,Ed} = ${f2(g.f_t_ed)} kN`),
      ],
      groups: [{ title: "Verificări", checks: r.checks }], figs: [],
    });
  }
  if (a.bracing) {
    const b = a.bracing;
    const groups = b.diagonal ? [{ title: `Diagonala · SLU · ${b.diagonal.combination}`, checks: b.diagonal.report.checks, report: b.diagonal.report }] : [];
    s.blocks.push({
      title: "Contravântuirea cu diagonale", util: b.max_utilization,
      lines: [
        `${b.facade_force > 0 ? `Presiunea pe fațadă ${f2(b.facade_pressure)} kN/m² → F = ${f2(b.facade_force)} kN · ` : ""}${b.combination}: F_{h,Ed} = ${f2(b.f_h_ed)} kN`,
        `${b.active} diagonale active pe o direcție, L = ${f2(b.length)} m la ${f2(b.angle_deg, 0)}°: F_{d,Ed} = F_h / (n·cos α) = ${f2(b.f_d_ed)} kN · la montanții panoului ±F_h·h/(n·b) = ${f2(b.f_vert_ed)} kN`,
      ],
      groups, figs: [],
    });
  }
  for (const j of a.joints) s.joints.push({ title: j.name, description: j.description, spec: j.spec, report: j.report });
  s.blocks.push({ title: "Reguli de alcătuire", util: a.rules.reduce((x, c) => Math.max(x, c.utilization), 0), lines: [], groups: [{ title: "NP 005 5.3.1.2, EC5 9.2.4.2 / 10.8.2", checks: a.rules }], figs: [] });
  s.notes.push(...a.notes);
  s.util = a.max_utilization;
  return s;
}

// ---------------- Grinzi metalice din plan ----------------
const steelRef = (r: string) => (/^(SR )?EN /.test(r) ? r : `SR EN 1993-1-1 ${r}`);
const steelCheck = (c: SteelCheck): CheckResult => ({
  reference: steelRef(c.reference), title: c.name, utilization: c.utilization,
  values: c.unit ? [{ symbol: "E_d", value: c.demand, unit: c.unit }, { symbol: "R_d", value: c.capacity, unit: c.unit }, { symbol: "x", value: c.x, unit: "m" }] : [{ symbol: "x", value: c.x, unit: "m" }],
});
const RESTRAINT_TEXT = { ends: "doar la reazeme (furcă)", spacing: "la distanța dată", continuous: "continue (fără flambaj lateral)" } as const;
const LOAD_POS_TEXT = { top: "pe talpa de sus (destabilizator)", center: "în centrul de tăiere", bottom: "pe talpa de jos" } as const;

async function steelSection(p: Project, pb: PlanBeam, lp: LoadPaths): Promise<Section> {
  const st = pb.steel!;
  const s = empty(pb.id, "steel", "", st.name);
  const r = await analyzePlanSteelBeam(planBeamInput(p, pb, lp));
  const a = r.analysis;
  const pr = a.profile;
  const sec = a.section;
  s.subtitle = `${st.profile} ${st.grade} · L = ${f2(wallLength(pb))} m`;
  s.data.push(
    ["Profil", `${st.profile} · h = ${pr.dims.h} · b = ${pr.dims.b} · t_w = ${pr.dims.tw} · t_f = ${pr.dims.tf} mm · ${f2(pr.mass, 1)} kg/m`],
    ["Caracteristici", `A = ${f2(pr.a / 100, 1)} cm² · I_y = ${f2(pr.iy / 1e4, 0)} cm⁴ · W_{pl,y} = ${f2(pr.wpl_y / 1e3, 1)} cm³ · I_z = ${f2(pr.iz / 1e4, 1)} cm⁴ · I_t = ${f2(pr.it / 1e4, 2)} cm⁴ · I_w = ${f2(pr.iw / 1e6, 0)} cm⁶`],
    ["Oțel", `${st.grade}: f_y = ${sec.fy} N/mm², E = 210000 N/mm², γ_{M0} = γ_{M1} = 1,00 (SR EN 1993-1-1/NA)`],
    ["Clasa secțiunii", `${sec.class} (talpa c/t = ${f2(sec.flange_ratio, 1)}, inima c/t = ${f2(sec.web_ratio, 1)}, ε = ${f2(sec.epsilon, 3)}) → W_y = ${f2(sec.w_y / 1e3, 1)} cm³`],
    ["Rezistențe", `M_{c,Rd} = ${f2(sec.mc_rd, 1)} kNm · A_v = ${f2(sec.av / 100, 1)} cm² · V_{pl,Rd} = ${f2(sec.vpl_rd, 1)} kN`],
    ["Schema", `simplu rezemată, L = ${f2(st.span)} m · legături laterale ${RESTRAINT_TEXT[st.restraint.kind]}${st.restraint.kind === "spacing" ? ` (${f2(st.restraint.spacing)} m)` : ""} · încărcarea ${LOAD_POS_TEXT[st.load_position]} · rezemare ${st.bearing ?? 100} mm`],
    ["Săgeți", `limite de proiect (EN 1990 A1.4): L/${st.limit_total} total, L/${st.limit_variable} din variabile`],
  );
  const actions = actionsOf(p);
  const loads = r.loads as { action: number; load: { kind: string; q?: number; x1?: number; x2?: number; p?: number; x?: number } }[];
  if (loads.length) {
    s.tables.push({ title: "Încărcări din elementele de pe grindă (caracteristice)", head: ["Acțiune", "Valoare", "Poziție"], rows: loads.map((l) => [actionName(actions, l.action), l.load.kind === "line" ? `${f2(l.load.q!)} kN/m` : `${f2(l.load.p!)} kN`, l.load.kind === "line" ? `x = ${f2(l.load.x1!)}–${f2(l.load.x2!)} m` : `x = ${f2(l.load.x!)} m`]) });
  }
  s.tables.push({ title: "Reacțiuni caracteristice (incl. greutatea proprie)", head: ["Acțiune", "Stânga [kN]", "Dreapta [kN]"], rows: r.reactions.map(([l, rr], i) => [actionName(actions, i), f2(l), f2(rr)]).filter((x) => x[1] !== f2(0) || x[2] !== f2(0)) });
  const uls = a.checks.filter((c) => !c.name.startsWith("Săgeată"));
  const sls = a.checks.filter((c) => c.name.startsWith("Săgeată"));
  const lines: string[] = [];
  for (const t of a.ltb.filter((t) => !t.skipped)) lines.push(`Flambaj lateral pe ${f2(t.length)} m: C_1 = ${f2(t.c1)} · C_2 = ${f2(t.c2, 3)} · z_g = ${f2(t.zg, 0)} mm · M_{cr} = ${f2(t.mcr, 1)} kNm · λ̄_{LT} = ${f2(t.lambda, 3)} · curba ${t.curve} (α_{LT} = ${f2(t.alpha)}) · χ_{LT} = ${f2(t.chi, 3)}${t.f !== 1 ? ` · k_c = ${f2(t.kc, 3)} · f = ${f2(t.f, 3)}` : ""} · χ_{LT,mod} = ${f2(t.chi_mod, 3)} · M_{b,Rd} = ${f2(t.mb_rd, 1)} kNm`);
  if (a.torsion) { const t = a.torsion; lines.push(`Torsiune (U): e = ${f2(t.e, 0)} mm față de centrul de tăiere · a = ${f2(t.a, 3)} m · m_T = ${f2(t.m, 3)} kNm/m · B = ${f2(t.bimoment, 3)} kNm² · M_{fl} = ${f2(t.m_flange)} kNm (M_{fl,Rd} = ${f2(t.m_flange_rd)}) · T = ${f2(t.t_support, 3)} kNm · τ_t = ${f2(t.tau_t, 1)} N/mm² · V_{pl,T,Rd} = ${f2(t.vpl_t_rd, 1)} kN`); }
  for (const w of a.web) lines.push(`Inima ${w.end ? "la reazem (tip c)" : "în câmp (tip a)"}: s_s = ${f2(w.ss, 0)} mm · k_F = ${f2(w.kf, 3)} · F_{cr} = ${f2(w.f_cr, 0)} kN · ℓ_y = ${f2(w.ly, 1)} mm · λ̄_F = ${f2(w.lambda, 3)} · χ_F = ${f2(w.chi, 3)} · F_{Rd} = ${f2(w.f_rd, 1)} kN`);
  s.blocks.push({
    title: st.name, info: `${st.profile} ${st.grade}`, util: a.max_utilization, lines,
    groups: [{ title: "SLU (combinațiile CR 0, valoarea maximă)", checks: uls.map(steelCheck) }, { title: "SLS · combinația caracteristică", checks: sls.map(steelCheck) }],
    figs: [],
  });
  s.notes.push(...a.notes, ...r.notes);
  s.util = a.max_utilization;
  return s;
}

const steelBeams = (p: Project) => (p.building?.beams ?? []).filter((b) => b.steel);

/** Elementele proiectului, în ordinea din arbore, cu id-ul folosit la selecție. */
export function reportItems(p: Project): { id: string; kind: SectionKind; name: string }[] {
  return [
    ...p.elements.map((e) => ({ id: e.id, kind: "beam" as const, name: e.beam.name })),
    ...steelBeams(p).map((b) => ({ id: b.id, kind: "steel" as const, name: b.steel!.name })),
    ...p.roofs.map((r) => ({ id: r.id, kind: "roof" as const, name: r.roof.name })),
    ...p.trusses.map((t) => ({ id: t.id, kind: "truss" as const, name: t.truss.name })),
    ...(p.structures ?? []).map((t) => ({ id: t.id, kind: "structure" as const, name: t.spec.name })),
    ...p.walls.map((w) => ({ id: w.id, kind: "wall" as const, name: w.wall.name })),
    ...p.floors.map((f) => ({ id: f.id, kind: "floor" as const, name: f.floor.name })),
    ...p.joints.map((j) => ({ id: j.id, kind: "joint" as const, name: j.name })),
  ];
}

/** Calculează toate elementele incluse; un element care dă eroare apare în breviar cu mesajul ei. */
export async function buildSections(p: Project, o: { diagrams: boolean }): Promise<Section[]> {
  const ex = new Set(p.report.excluded);
  let lp: Promise<LoadPaths> | null = null;
  const paths = () => (lp ??= buildingLoadPaths(loadPathsInput(p)));
  const jobs: [string, SectionKind, string, () => Promise<Section>][] = [
    ...p.elements.map((e) => [e.id, "beam", e.beam.name, () => beamSection(p, e, o)] as [string, SectionKind, string, () => Promise<Section>]),
    ...steelBeams(p).map((b) => [b.id, "steel", b.steel!.name, async () => steelSection(p, b, await paths())] as [string, SectionKind, string, () => Promise<Section>]),
    ...p.roofs.map((r) => [r.id, "roof", r.roof.name, () => roofSection(p, r, o)] as [string, SectionKind, string, () => Promise<Section>]),
    ...p.trusses.map((t) => [t.id, "truss", t.truss.name, () => trussSection(p, t)] as [string, SectionKind, string, () => Promise<Section>]),
    ...(p.structures ?? []).map((t) => [t.id, "structure", t.spec.name, () => structureSection(p, t)] as [string, SectionKind, string, () => Promise<Section>]),
    ...p.walls.map((w) => [w.id, "wall", w.wall.name, () => wallSection(p, w)] as [string, SectionKind, string, () => Promise<Section>]),
    ...p.floors.map((f) => [f.id, "floor", f.floor.name, () => floorSection(p, f)] as [string, SectionKind, string, () => Promise<Section>]),
    ...p.joints.map((j) => [j.id, "joint", j.name, () => jointSection(p, j)] as [string, SectionKind, string, () => Promise<Section>]),
  ];
  return Promise.all(
    jobs.filter(([id]) => !ex.has(id)).map(async ([id, kind, name, run]) => {
      try {
        return await run();
      } catch (e) {
        const s = empty(id, kind, "", name);
        s.error = String(e);
        return s;
      }
    }),
  );
}

/** Materialele folosite în elementele incluse (pentru tabelul cu valorile caracteristice). */
export function usedMaterials(p: Project): string[] {
  const ex = new Set(p.report.excluded);
  const out = new Set<string>();
  const add = (m?: MemberDesign | null) => m && out.add(m.material);
  for (const e of p.elements) if (!ex.has(e.id)) add(e.beam.member);
  for (const r of p.roofs) if (!ex.has(r.id)) Object.values(r.roof.members).forEach(add);
  for (const t of p.trusses) if (!ex.has(t.id)) Object.values(t.truss.members).forEach(add);
  for (const w of p.walls) if (!ex.has(w.id)) Object.values(w.wall.members).forEach(add);
  for (const st of p.structures ?? []) if (!ex.has(st.id)) st.spec.sections.forEach((g) => add(g.member));
  for (const j of p.joints) {
    if (ex.has(j.id) || j.connector || j.foundation) continue;
    if (j.notch) { out.add(j.notch.spec.strut); out.add(j.notch.spec.chord); continue; }
    if (j.seat) { out.add(j.seat.spec.rafter.material); out.add(j.seat.spec.purlin.material); continue; }
    if (j.node) { for (const m of j.node.spec.members) out.add(m.material); continue; }
    if (j.shoe) { out.add(j.shoe.spec.member.material); continue; }
    if (j.assembly) { for (const m of j.assembly.spec.members) out.add(m.material); continue; }
    out.add(j.spec.member1.material); if (j.spec.member2) out.add(j.spec.member2.material);
  }
  return [...out];
}

export const actionKindLabel = (k: string) => ACTION_KINDS.find((x) => x.id === k)?.label ?? k;
