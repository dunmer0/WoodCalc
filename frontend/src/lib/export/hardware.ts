// Feroneria pentru extras: tije cu nume de comandă, plăci, conectori și ancore, din îmbinările
// calculate (ale proiectului, ale șarpantelor și ale fermelor).
import { orElse } from "../invoke";
import { analyzeNode, overallB, timberGrip, type FastenerGroup, type NodeSpec, type P2 } from "../nodes/nodes";
import type { JointState } from "../project.svelte";
import { analyzeShoe, type Anchors } from "../nodes/shoe";
import { fmtNum, type Fastener, type JointSpec, type RoofAnalysis, type RoofJointResult, type RoofSpec, type TrussAnalysis, type TrussSpec } from "../types";
import { joiningCount, packs } from "../structure/cuts";
import { groupB, joinedOf, spacedOf, type StructureSpec } from "../structure/structure3d";
import type { Hardware } from "./types";
import { snap } from "../util";

const num = (x: number) => fmtNum(x, Number.isInteger(x) ? 0 : 1);
/** Clasa buloanelor după fu; la dorni oțelul profilului */
const BOLT_GRADE: Record<number, string> = { 400: "4.6", 500: "5.6", 600: "6.8", 800: "8.8", 1000: "10.9" };
const DOWEL_STEEL: Record<number, string> = { 360: "S235", 430: "S275", 490: "S355", 510: "S355" };

/** `grip` = grosimea strânsă [mm], pentru tijele fără lungime dată (buloane, dorni) */
export function fastenerHw(f: Fastener, count: number, place: string, grip?: number): Hardware {
  const size = (pre: string) => `${pre}${num(f.d)}${f.length > 0 ? `×${num(f.length)}` : grip ? `, strângere ${num(grip)} mm` : ""}`;
  let name: string;
  switch (f.kind) {
    case "nail_smooth": name = `Cui neted ${size("Ø")}`; break;
    case "nail_ring": name = `Cui cu profil ${size("Ø")}`; break;
    case "screw": name = f.eta_screw ? `Șurub ${f.eta_screw}, ${size("Ø")}` : `Șurub pentru lemn ${size("Ø")}`; break;
    case "bolt": name = `Bulon ${size("M")}, ${BOLT_GRADE[f.f_u] ?? `fu ${f.f_u}`}`; break;
    case "dowel": name = `Dorn ${size("Ø")}, ${DOWEL_STEEL[f.f_u] ?? `fu ${f.f_u}`}`; break;
  }
  return { kind: "fastener", name, count, place };
}

/** Grosimea străbătută de o tijă care trece prin toată îmbinarea [mm] */
function grip(s: JointSpec): number {
  const t2 = s.member2?.t ?? 0, plate = "plate_t" in s.joint ? s.joint.plate_t : 0;
  switch (s.joint.kind) {
    case "timber_single": return s.member1.t + t2;
    case "timber_double": return 2 * s.member1.t + t2;
    case "steel_outer": return s.member1.t + 2 * plate;
    default: return s.member1.t + plate;
  }
}

/** Tijele din barele compuse. La fururile pieselor distanțate: cuiele din ambele părți, buloanele prin toate piesele */
export function packHardware(s: StructureSpec): Hardware[] {
  const out: Hardware[] = [];
  const all = packs(s);
  s.sections.forEach((g, k) => {
    const pf = spacedOf(g)?.fasteners, list = all.filter((f) => s.bars[f.bar].section === k);
    if (!pf || !list.length) return;
    const each = pf.rows * pf.per_row, long = pf.fastener.kind === "bolt" || pf.fastener.kind === "dowel";
    // un bulon trece prin toate fururile de la aceeași înălțime
    const count = long ? (each * list.length) / ((g.pieces ?? 2) - 1) : 2 * each * list.length;
    out.push(fastenerHw(pf.fastener, count, `fururile: ${g.name}`, long ? groupB(g) : undefined));
  });
  // piesele alăturate: buloanele trec prin tot, cuiele și șuruburile se bat pe fiecare plan
  for (const [k, n] of joiningCount(s)) {
    const g = s.sections[k], f = joinedOf(g)!.fastener, long = f.kind === "bolt" || f.kind === "dowel";
    out.push(fastenerHw(f, long ? n : n * ((g.pieces ?? 2) - 1), `piesele alăturate: ${g.name}`, long ? groupB(g) : undefined));
  }
  return out;
}

const STEEL = 7.85e-6; // kg/mm³
const area = (o: P2[]) => Math.abs(o.reduce((a, p, i) => { const q = o[(i + 1) % o.length]; return a + p[0] * q[1] - q[0] * p[1]; }, 0)) / 2;

/** Placa de oțel: dreptunghiul care cuprinde conturul; masa din aria reală */
function plateHw(t: number, outline: P2[], count: number, place: string): Hardware {
  if (outline.length < 3) return { kind: "plate", name: `Tablă ${num(t)} mm (dimensiuni după detaliu)`, count, place };
  const w = (i: 0 | 1) => Math.ceil(Math.max(...outline.map((p) => p[i])) - Math.min(...outline.map((p) => p[i])) - 1e-6);
  return { kind: "plate", name: `Placă ${num(t)}×${w(0)}×${w(1)} mm`, count, mass: area(outline) * t * STEEL, place };
}

function anchorHw(a: Anchors | null, place: string): Hardware[] {
  return a?.positions.length ? [{ kind: "anchor", name: `${/ M\d+\b/.test(a.label) ? a.label : `${a.label || "Ancoră"} M${num(a.d)}`}${a.design?.h_ef ? `, h_ef = ${num(a.design.h_ef)} mm` : ""}`, count: a.positions.length, place }] : [];
}

/** Plăcile unei îmbinări simple cu două piese (dimensiunile nu sunt în calcul, decât la benzi) */
function jointPlates(s: JointSpec, place: string): Hardware[] {
  if (!("plate_t" in s.joint)) return [];
  const count = s.joint.kind === "steel_outer" || s.both_faces ? 2 : 1;
  const name = s.strap ? `Bandă perforată ${num(s.strap.width)}×${num(s.strap.t)} mm` : `Tablă ${num(s.joint.plate_t)} mm (dimensiuni după detaliu)`;
  return [{ kind: "plate", name, count, place }];
}

/** Tijele unui grup, cu ambele fețe când se bat din fiecare parte */
export const perFace = (g: FastenerGroup, pos: string | null | undefined) =>
  Math.max(1, g.rows) * Math.max(1, g.per_row) * ((g.plate_position ?? pos) === "both_faces_single" ? 2 : 1);

async function nodeHw(spec: NodeSpec, place: string): Promise<Hardware[]> {
  const out: Hardware[] = [];
  // placa perforată (când nodul o are) vine cu modelul și formatul ei
  const plate = spec.plate as (NodeSpec["plate"] & { perforated?: { model?: string; width?: number; length?: number } | null }) | null;
  for (const m of spec.members) for (const g of [m.group, ...(m.extra_groups ?? [])]) {
    if (!g) continue;
    const pos = g.plate_position ?? plate?.position;
    const t = g.link.kind === "timber" ? timberGrip(m, spec.members[g.link.target], g.link) : overallB(m) + (plate?.t ?? 0) * (pos === "outer_both" ? 2 : 1);
    out.push(fastenerHw(g.fastener, perFace(g, plate?.position), place, t));
  }
  if (plate) {
    const n = plate.position === "outer_both" || plate.position === "both_faces_single" ? 2 : 1;
    if (plate.perforated) {
      const q = plate.perforated;
      out.push({ kind: "plate", name: `Placă perforată ${q.model ?? ""} ${q.width && q.length ? `${num(q.width)}×${num(q.length)}×${num(plate.t)} mm` : `${num(plate.t)} mm`}`.replace(/\s+/g, " "), count: n, place });
    } else {
      let outline = plate.outline;
      if (outline.length < 3) {
        // conturul automat se află din calcul, cu eforturi nule
        const zero = spec.members.map(() => ({ n: 0, v: 0, m: 0 }));
        outline = (await analyzeNode({ ...spec, plate: { ...plate, fe: false } }, [], [], [{ name: "contur", duration: "short_term", forces: zero }]).catch(orElse(null)))?.outline ?? [];
      }
      out.push(plateHw(plate.t, outline, n, place));
    }
  }
  return out;
}

/** Feroneria unei îmbinări din proiect */
export async function jointHardware(js: JointState): Promise<{ hardware: Hardware[]; notes: string[] }> {
  const r = await oneJoint(js);
  // îmbinarea unui grup de noduri dintr-o structură 3D: o dată la fiecare nod
  const places = js.from3d?.cover?.places.length ?? 1;
  return { ...r, hardware: r.hardware.map((h) => ({ ...h, count: h.count * places })) };
}

/** Feroneria unui singur nod */
async function oneJoint(js: JointState): Promise<{ hardware: Hardware[]; notes: string[] }> {
  const place = "";
  if (js.notch) return { hardware: [], notes: ["chertare: fără tije în calcul"] };
  if (js.seat) {
    const s = snap(js.seat.spec);
    const a = s.anchor;
    const plates: Hardware[] = a ? [
      { kind: "connector", name: `Plăcuță-ancoră pană-căprior ${a.model}`, count: 2, place },
      { kind: "fastener", name: "Cui cu profil Ø4×40", count: 2 * a.nails, place },
    ] : [];
    return { hardware: [fastenerHw(s.fastener, s.count, place), ...plates], notes: [`căprior chertat ${num(s.depth)} mm pe pană`] };
  }
  if (js.connector) {
    const c = js.connector.spec;
    return {
      hardware: [
        { kind: "connector", name: c.model || "Conector metalic", count: c.count, place },
        ...c.flanges.filter((f) => f.count > 0).map((f) => fastenerHw(f.fastener, f.count * c.count, place)),
      ], notes: [],
    };
  }
  if (js.node) return { hardware: await nodeHw(snap(js.node.spec), place), notes: [] };
  if (js.shoe) {
    const s = snap(js.shoe.spec);
    const r = await analyzeShoe(s, [], [], [{ name: "extras", duration: "short_term", forces: { n: 0, v: 0, m: 0, v_lat: 0 } }]);
    const mass = (label: string) => { const d = label.match(/^PL([\d.]+)×([\d.]+) L=([\d.]+)$/); return d ? +d[1] * +d[2] * +d[3] * STEEL : null; };
    return {
      hardware: [
        ...r.items.map((i): Hardware => ({ kind: "plate", name: i.label.replace(/^PL([\d.]+)×([\d.]+) L=([\d.]+)$/, "Placă $1×$2×$3 mm"), count: i.count, mass: mass(i.label), place })),
        ...s.groups.map((g) => fastenerHw(g.fastener, perFace(g, null), place, s.member.b + 2 * s.side.t)),
        ...anchorHw(s.anchors, place),
      ], notes: ["plăcile papucului se sudează între ele"],
    };
  }
  if (js.assembly) {
    const s = snap(js.assembly.spec);
    return {
      hardware: [
        ...s.plates.map((q) => plateHw(q.t, q.outline, 1, place)),
        ...s.groups.map((g) => fastenerHw(g.fastener, g.points.length, place, s.members[g.member].b + (g.layout.kind === "through" ? s.plates[g.plate].t + (s.plates[g.layout.plate2]?.t ?? 0) : s.plates[g.plate].t))),
        ...anchorHw(s.anchors, place),
      ], notes: s.plates.length > 1 ? ["plăcile piesei metalice se sudează între ele"] : [],
    };
  }
  const s = snap(js.spec);
  const n = Math.max(1, s.rows) * Math.max(1, s.per_row) * (s.both_faces ? 2 : 1);
  return { hardware: [fastenerHw(s.fastener, n, place, grip(s)), ...jointPlates(s, place)], notes: [] };
}

const groupHw = (j: RoofJointResult, times: number, place: string) => fastenerHw(j.spec.fastener, j.report.fasteners * times, place, grip(j.spec));

/**
 * Feroneria șarpantei din îmbinările calculate. `rafters` = câți căpriori are (toate apele),
 * `pairs` = perechile de căpriori de la coamă, `collars` = câți clești (o pereche dublă = unul),
 * `plates` = lungimile cosoroabelor [m].
 */
export function roofHardware(roof: RoofSpec, a: RoofAnalysis, rafters: number, pairs: number, collars: number, plates: number[]): Hardware[] {
  const out: Hardware[] = [];
  const tie = roof.joints?.rafter_tie;
  const rows = new Set((a.joints ?? []).filter((j) => j.name.endsWith("– căprior")).map((j) => j.name)).size || 1;
  for (const j of a.joints ?? []) {
    if (j.name.startsWith("Ancoră · ")) {
      // aceeași ancoră pe toate cosoroabele, la pasul din datele șarpantei
      if (out.some((h) => h.kind === "anchor")) continue;
      const step = Math.max(0.1, roof.geometry.anchor_spacing || 1), f = j.spec.fastener;
      const count = plates.reduce((n, L) => n + Math.max(1, Math.ceil(L / step - 1e-6)) + 1, 0);
      out.push({ kind: "anchor", name: `Ancoră M${num(f.d)}, ${BOLT_GRADE[f.f_u] ?? `fu ${f.f_u}`}, prin cosoroabă de ${num(j.spec.member1.t)} mm`, count, place: "cosoroabă în centură" });
    } else if (j.name.startsWith("Ancoră căprior–")) {
      const per = Math.max(1, tie?.per_rafter ?? 1) * rafters;
      const where = j.name.replace("Ancoră căprior–", "căprior pe ").replace(/ · .*/, "");
      if (j.name.endsWith("pe căprior")) out.push({ kind: "connector", name: `Ancoră de căprior ${tie?.model || "bandă perforată"}`, count: per, place: where });
      out.push(groupHw(j, per, where));
    } else if (j.name.startsWith("Coamă")) out.push(groupHw(j, pairs, "coamă"));
    else if (j.name.endsWith("– căprior")) out.push(groupHw(j, (2 * collars) / rows, "clești pe căpriori"));
    else if (j.name.startsWith("Petrecerea")) out.push(groupHw(j, rafters, "petrecerea căpriorilor"));
    else if (j.name.includes("eclise")) out.push(groupHw(j, 2 * rafters, "eclisele căpriorilor"));
  }
  return out;
}

/** Plăcile și tijele din nodurile unei ferme */
export function trussHardware(t: TrussSpec, a: TrussAnalysis): Hardware[] {
  const js = a.joints ?? [];
  if (!t.joints?.enabled || !js.length) return [];
  const nodes = new Set(js.map((g) => g.node)).size;
  const node = t.joints.node;
  // plăci multi-cui: câte una pe fiecare față a fiecărui nod, fără tije separate
  if (node.kind === "punched_plates") return [{ kind: "plate", name: `Placă multi-cui ${node.plate.name}, ${num(node.plate.t)} mm (dimensiuni după detaliu)`, count: 2 * nodes, place: "nodurile fermei" }];
  const faces = node.kind === "nailed_plates" || js.some((g) => g.spec?.joint.kind === "steel_outer" || g.spec?.both_faces) ? 2 : 1;
  return [
    { kind: "plate", name: `Placă de nod, tablă ${num(node.plate_t)} mm (dimensiuni după detaliu)`, count: faces * nodes, place: "nodurile fermei" },
    ...js.flatMap((g) => (g.spec ? [fastenerHw(g.spec.fastener, g.fasteners, "nodurile fermei", grip(g.spec))] : [])),
  ];
}
