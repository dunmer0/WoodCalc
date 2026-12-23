// Toate îmbinările unei structuri 3D: nodurile identice (aceleași secțiuni și unghiuri, rotite sau
// oglindite) fac o singură îmbinare, dimensionată la eforturile fiecărui nod din grup.
import { nodeUtils } from "./assembly";
import { invoke } from "./invoke";
import type { ForceSet, MemberForces, NodeFromModel, NodeSpec } from "./nodes";
import { applySetup, fitPlate, passes, plateGroups, type PlateSetup } from "./plateSetup";
import { newJoint, type JointState, type Project } from "./project.svelte";
import { analyzeSeat, sizeSeat, structureSeats, type SeatGroup, type SeatLoads, type SeatState } from "./seat";
import { dot, structureInput, type Node3dKind, type StructureState, type V3 } from "./structure3d";

/** Un nod al structurii, în planul îmbinării; `turn` = cât se rotesc piesele îmbinării aici [°] */
export interface JointPlace { node: number; normal: V3; turn: number;
  /** Căpriorul așezat pe pană: barele lui */
  bars?: number[] }
interface JointLoads { places: JointPlace[]; forces: MemberForces[][] }
export interface JointGroup { key: string; vertical: boolean; joint: NodeFromModel; loads: JointLoads[] }

/** Alcătuirile din care se poate alege la un nod */
export interface JointOption { id: string; label: string; kind: Node3dKind; setup?: PlateSetup }
export const PLATE_OPTIONS: (JointOption & { setup: PlateSetup })[] = [
  { id: "perf-nail", kind: "plates", label: "Perforate pe ambele fețe, cuie", setup: { place: "both", perforated: true, fix: "nail" } },
  { id: "perf-screw", kind: "plates", label: "Perforate pe ambele fețe, șuruburi", setup: { place: "both", perforated: true, fix: "screw" } },
  { id: "perf-one", kind: "plates", label: "Perforată pe o față, cuie", setup: { place: "one", perforated: true, fix: "nail" } },
  { id: "own-screw", kind: "plates", label: "Custom pe ambele fețe, șuruburi", setup: { place: "both", perforated: false, fix: "screw" } },
  { id: "own-bolt", kind: "plates", label: "Custom pe ambele fețe, buloane", setup: { place: "both", perforated: false, fix: "bolt" } },
  { id: "slot", kind: "plates", label: "Custom în mijloc (fantă), dornuri", setup: { place: "slot", perforated: false, fix: "dowel" } },
];
export const TIMBER_OPTIONS: JointOption[] = [
  { id: "nails", kind: "nails", label: "Lemn pe lemn, cuie" },
  { id: "screws", kind: "screws", label: "Lemn pe lemn, șuruburi" },
  { id: "bolts", kind: "bolts", label: "Lemn pe lemn, buloane" },
];
const OPTIONS: JointOption[] = [...PLATE_OPTIONS, ...TIMBER_OPTIONS];
/** Ordinea încercată la alegerea automată: stâlpii și contrafișele pe plăcuțe, căpriorii pe pane
 *  cu șuruburi, apoi ce e mai puternic. */
const AUTO = {
  vertical: ["perf-nail", "perf-screw", "own-screw", "own-bolt", "slot", "bolts"],
  sloped: ["screws", "bolts", "perf-nail", "own-screw", "own-bolt"],
};

/** Îmbinarea făcută pentru un grup de noduri (în `JointState.from3d`) */
export interface JointCover {
  places: JointPlace[];
  /** Amprenta geometriei nodului: aceeași = tijele se păstrează la actualizare */
  key: string;
  option: string;
  /** Alcătuirea a fost aleasă de program, nu de tine */
  auto: boolean;
  /** Amprenta structurii și a încărcărilor la ultimul calcul */
  stamp: string;
}

/** Căpriorii așezați pe pane: singura alcătuire a lor */
export const SEAT = "seat";

/** Datele din care ies eforturile nodurilor, ca amprentă scurtă */
export function structureStamp(st: StructureState, p: Project): string {
  const { name: _n, template: _t, source: _s, wall_links: _w, ...model } = st.spec;
  const text = JSON.stringify([model, p.actions, p.snow, p.wind]);
  let h = 5381;
  for (let i = 0; i < text.length; i++) h = ((h * 33) ^ text.charCodeAt(i)) >>> 0;
  return `${text.length}-${h.toString(36)}`;
}

export const jointsOf = (p: Project, structure: string) => p.joints.filter((j) => j.from3d?.structure === structure);

/** Utilizarea cea mai mare a îmbinărilor din fiecare nod al structurii (null = necalculată) */
export function nodeJointUtils(p: Project, structure: string): Map<number, number | null> {
  const out = new Map<number, number | null>();
  for (const j of jointsOf(p, structure)) {
    const f = j.from3d!;
    for (const n of new Set(f.cover?.places.map((x) => x.node) ?? [f.node])) {
      const old = out.get(n);
      out.set(n, j.lastUtil === null ? (old ?? null) : Math.max(old ?? 0, j.lastUtil));
    }
  }
  return out;
}

const setsOf = (loads: JointLoads[]): ForceSet[] =>
  loads.map((l) => ({ name: `N${l.places[0].node + 1}`, forces: l.forces }));

/** Rolul piesei, fără numărul ei: „Pană streașină A1 · 6 / …” → „Pană streașină” */
const role = (name: string) => name.split(" / ")[0].replace(/\s+([A-Z]{0,2}\d+.*|·.*)$/, "").trim() || name;

/** Mărește grupurile de tije până trec în calculul plan (plăcile custom și lemn pe lemn) */
async function growFasteners(spec: NodeSpec, quick: (s: NodeSpec) => Promise<number>): Promise<NodeSpec> {
  let best = spec, bestU = Infinity;
  for (const more of [0, 1, 2, 4]) {
    const s = structuredClone(spec);
    const groups = s.plate ? plateGroups(s) : s.members.flatMap((m) => (m.group ? [m.group] : []));
    for (const g of groups) g.per_row += more;
    // la căutare placa e rigidă, ca să fie rapidă; verificarea finală e completă
    if (s.plate) s.plate.fe = false;
    const u = await quick(s).catch(() => Infinity);
    if (u < bestU || more === 0) [best, bestU] = [s, u];
    if (passes(u)) break;
  }
  if (best.plate && spec.plate) best.plate.fe = spec.plate.fe;
  return best;
}

export class JointPlanner {
  private byKind = new Map<Node3dKind, Promise<JointGroup[]>>();
  /** `st` și `p`: copii simple (fără proxy) */
  constructor(private st: StructureState, private p: Project) {}

  groups(kind: Node3dKind = "plates"): Promise<JointGroup[]> {
    let g = this.byKind.get(kind);
    if (!g) {
      g = invoke<JointGroup[]>("structure3d_joints", { input: structureInput(this.st.spec, this.p.actions, this.p.snow, this.p.wind), kind });
      this.byKind.set(kind, g);
    }
    return g;
  }

  private seatGroups?: Promise<SeatGroup[]>;
  /** Căpriorii așezați pe pane, pe grupuri de reazeme identice */
  seats(): Promise<SeatGroup[]> {
    return (this.seatGroups ??= structureSeats(this.st.spec, this.p.actions, this.p.snow, this.p.wind));
  }

  /** Reazemele de care răspunde grupul: fără cele la care ai făcut deja tu o îmbinare */
  openSeats(g: SeatGroup): SeatLoads[] {
    const mine = jointsOf(this.p, this.st.id).map((j) => j.from3d!).filter((f) => f.kind === SEAT && !f.cover);
    return g.loads
      .map((l) => ({ ...l, places: l.places.filter((x) => !mine.some((f) => f.node === x.node && f.normal && dot(f.normal, x.normal) > 0.999)) }))
      .filter((l) => l.places.length);
  }

  /** Scrie grupul de reazeme în îmbinare; `resize` = alege din nou șurubul, altfel păstrează alcătuirea */
  async writeSeat(g: SeatGroup, loads: SeatLoads[], j: JointState, resize: boolean) {
    const places = loads.flatMap((l) => l.places);
    const state: SeatState = {
      spec: j.seat && !resize ? j.seat.spec : g.input.spec,
      forces: loads[0].forces, direct: [], actions: g.input.actions, names: g.names,
      others: loads.slice(1).map((l) => ({ name: `N${l.places[0].node + 1}`, forces: l.forces })),
      notes: [
        `Îmbinarea se repetă la ${places.length === 1 ? "un singur reazem" : `${places.length} reazeme`}, în nodurile ${nodeList(places)}. E verificată la eforturile fiecăruia; ipotezele fără nume de nod sunt ale nodului ${places[0].node + 1}.`,
        ...g.notes,
      ],
    };
    if (resize || !j.seat) state.spec = await sizeSeat(state, g.input.actions);
    const r = await analyzeSeat(state, g.input.actions);
    j.mode = "actions";
    j.seat = state;
    j.from3d = {
      structure: this.st.id, node: places[0].node, normal: places[0].normal, kind: SEAT,
      cover: { places, key: g.key, option: SEAT, auto: true, stamp: structureStamp(this.st, this.p) },
    };
    j.lastUtil = r.max_utilization;
  }
  createSeat(g: SeatGroup, n: number): JointState {
    const where = { eave: "", over: "", top: ", sus", ridge: ", la coamă" }[g.input.spec.position];
    return newJoint(`J${n} · ${role(g.names[0])} pe ${role(g.names[1]).toLowerCase()}${where} (${this.st.spec.name})`);
  }

  private utils(g: JointGroup, loads: JointLoads[]) {
    const [first, ...others] = setsOf(loads);
    return nodeUtils({ actions: g.joint.input.actions, forces: first.forces, direct: [], others });
  }

  /** Dimensionează un grup cu alcătuirea dată; `loads` = nodurile de care răspunde */
  async size(k: number, loads: JointLoads[], id: string): Promise<{ spec: NodeSpec; utilization: number; option: string }> {
    const opt = OPTIONS.find((o) => o.id === id)!;
    const g = (await this.groups(opt.kind))[k];
    let spec = structuredClone(g.joint.input.spec);
    const { quick, full } = this.utils(g, loads);
    if (opt.setup) applySetup(spec, opt.setup);
    if (spec.plate?.perforated) return { utilization: (await fitPlate(spec, quick, full, 4)).utilization, spec, option: id };
    spec = await growFasteners(spec, quick);
    return { spec, utilization: await full(spec).catch(() => Infinity), option: id };
  }

  /** Prima alcătuire care trece; dacă niciuna nu trece, cea mai puțin depășită */
  async auto(k: number, loads: JointLoads[]) {
    const g = (await this.groups())[k];
    let best: Awaited<ReturnType<JointPlanner["size"]>> | undefined;
    for (const id of g.vertical ? AUTO.vertical : AUTO.sloped) {
      const r = await this.size(k, loads, id);
      if (!best || r.utilization < best.utilization) best = r;
      if (passes(r.utilization)) break;
    }
    return best!;
  }

  /** Îmbinarea existentă la eforturile de acum, cu tijele ei */
  async recheck(k: number, loads: JointLoads[], j: JointState): Promise<number> {
    const g = (await this.groups())[k];
    const [first, ...others] = setsOf(loads);
    const { full } = nodeUtils({ actions: g.joint.input.actions, forces: first.forces, direct: [], others, engine3d: j.node!.engine3d, spacing: j.node!.spacing });
    return full(j.node!.spec).catch(() => Infinity);
  }

  /** Nodurile de care răspunde grupul: fără cele la care ai făcut deja tu o îmbinare în același plan */
  open(g: JointGroup): JointLoads[] {
    const mine = jointsOf(this.p, this.st.id).map((j) => j.from3d!).filter((f) => !f.cover);
    const parallel = (a: V3, b: V3 | null) => !b || Math.abs(a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) > 0.999;
    return g.loads
      .map((l) => ({ ...l, places: l.places.filter((x) => !mine.some((f) => f.node === x.node && parallel(x.normal, f.normal))) }))
      .filter((l) => l.places.length);
  }

  /** Scrie grupul în îmbinare: eforturile fiecărui nod și locurile din structură */
  async write(k: number, loads: JointLoads[], j: JointState, r: { spec?: NodeSpec; utilization: number; option: string; auto: boolean }) {
    const g = (await this.groups())[k];
    const [first, ...others] = setsOf(loads);
    const places = loads.flatMap((l) => l.places);
    const { input, notes } = g.joint;
    j.mode = "actions";
    const spec = r.spec ?? j.node!.spec;
    // unghiurile desenate sunt ale primului nod din grup
    if (!r.spec) spec.members.forEach((m, i) => { m.angle_deg = input.spec.members[i].angle_deg; });
    j.node = {
      ...(j.node ?? { direct: [] }), spec, forces: first.forces, actions: input.actions, others,
      notes: [
        `Îmbinarea se repetă în ${places.length === 1 ? "un singur nod" : `${places.length} noduri`} (${nodeList(places)}). E verificată la eforturile fiecăruia; ipotezele fără nume de nod sunt ale nodului ${places[0].node + 1}.`,
        ...notes.slice(1).filter((n) => !n.startsWith("Tijele sunt propuse")),
        "Tijele sunt propuse după secțiunile pieselor. Capetele pieselor sunt estimate: verifică-le pe detaliu.",
      ],
    };
    j.from3d = {
      structure: this.st.id, node: places[0].node, normal: places[0].normal, kind: OPTIONS.find((o) => o.id === r.option)!.kind,
      cover: { places, key: g.key, option: r.option, auto: r.auto, stamp: structureStamp(this.st, this.p) },
    };
    j.lastUtil = r.utilization;
  }

  async create(k: number, n: number): Promise<JointState> {
    const g = (await this.groups())[k];
    const roles = [...new Set(g.joint.input.spec.members.map((m) => role(m.name)))];
    return newJoint(`J${n} · ${roles.join(" + ")} (${this.st.spec.name})`);
  }
}

/** „5, 7, 9 și încă 12” */
export function nodeList(places: JointPlace[], max = 6): string {
  const n = [...new Set(places.map((x) => x.node + 1))];
  return n.length > max ? `${n.slice(0, max).join(", ")} și încă ${n.length - max}` : n.join(", ");
}
