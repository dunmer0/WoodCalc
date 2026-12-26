// Toate îmbinările unei structuri 3D: nodurile identice (aceleași secțiuni și unghiuri, rotite sau
// oglindite) fac o singură îmbinare, dimensionată la eforturile fiecărui nod din grup.
import { nodeUtils } from "../nodes/assembly";
import { invoke, orElse } from "../invoke";
import { criticalCases, type ForceSet, type MemberForces, type NodeCase, type NodeFromModel, type NodeSpec } from "../nodes/nodes";
import { applySetup, fitPlate, passes, plateGroups, type PlateSetup } from "../nodes/plateSetup";
import { newJoint, seismicSite, type JointState, type Project } from "../project.svelte";
import { analyzeSeat, sizeSeat, structureSeats, type SeatGroup, type SeatLoads, type SeatReport, type SeatState } from "../joints/seat";
import { dot, groupB, structureInput, type Node3dKind, type StructureSpec, type StructureState, type V3, withoutViews } from "./structure3d";

/** Un nod al structurii, în planul îmbinării; `turn` = cât se rotesc piesele îmbinării aici [°] */
export interface JointPlace { node: number; normal: V3; turn: number;
  /** Căpriorul așezat pe pană: barele lui */
  bars?: number[];
  /** Căprior din planul unui cadru cu popă: trebuie să poată luneca pe pană */
  frame?: boolean }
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
  // îmbinările vechi luau secțiunile rotite și stâlpii văzuți pe lat ca și cum ar sta pe cant: cer recalculare
  const laid = st.spec.bars.some((b) => {
    const g = st.spec.sections[b.section], i = st.spec.nodes[b.i], j = st.spec.nodes[b.j];
    return g && i && j && groupB(g) !== g.member.section.h && (b.roll_deg !== 0 || Math.hypot(i.x - j.x, i.y - j.y) < 0.05 * Math.abs(i.z - j.z));
  });
  const text = JSON.stringify([model, p.actions, p.snow, p.wind, ...(p.seismic?.enabled ? [p.seismic.site] : []), ...(laid ? ["lay"] : [])], withoutViews);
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
async function growFasteners(spec: NodeSpec, quick: (s: NodeSpec) => Promise<number>, full: (s: NodeSpec) => Promise<number>): Promise<{ spec: NodeSpec; utilization: number }> {
  const seen: { s: NodeSpec; u: number }[] = [];
  let best = { spec, utilization: Infinity }, checked = 0;
  const complete = async (s: NodeSpec) => {
    const c = structuredClone(s);
    if (c.plate && spec.plate) c.plate.fe = spec.plate.fe;
    const u = await full(c).catch(orElse(Infinity));
    checked++;
    if (u < best.utilization || checked === 1) best = { spec: c, utilization: u };
  };
  for (const row of [0, 1]) {
    for (const more of [0, 1, 2, 4]) {
      const s = structuredClone(spec);
      const groups = s.plate ? plateGroups(s) : s.members.flatMap((m) => (m.group ? [m.group] : []));
      for (const g of groups) {
        g.per_row += more;
        g.rows += row;
        // două rânduri de buloane groase nu încap la distanța de margine
        if (row && g.fastener.kind === "bolt") g.fastener.d = Math.min(g.fastener.d, 12);
      }
      // la căutare placa e rigidă, ca să fie rapidă; verificarea finală e completă
      if (s.plate) s.plate.fe = false;
      const u = await quick(s).catch(orElse(Infinity));
      seen.push({ s, u });
      if (!passes(u)) continue;
      await complete(s);
      if (passes(best.utilization) || checked >= 4) return best;
    }
  }
  if (!checked) await complete(seen.reduce((a, b) => (b.u < a.u ? b : a)).s);
  return best;
}

/** Rigiditatea de la care pornește căutarea: Kser al unui singur șurub Ø8 [kN/mm] */
const FIRST_SLIP = 3;
/** Cât poate luneca un șurub care a ajuns la capacitate, fără să se rupă [mm]; EN 26891 merge până la 15 */
const MAX_SLIP = 5;

/** Capătul de jos al căpriorului așezat în nod; prelungirea liberă de sub pană nu contează */
function lowerEnd(spec: StructureSpec, node: number, bars: number[]): { k: number; end: "i" | "j" } | null {
  const other = (k: number) => (spec.bars[k].i === node ? spec.bars[k].j : spec.bars[k].i);
  const up = [...bars].sort((a, b) => spec.nodes[other(b)].z - spec.nodes[other(a)].z);
  const tail = up.slice(1);
  if (tail.some((k) => spec.bars.filter((b) => b.i === other(k) || b.j === other(k)).length > 1)) return null;
  return { k: up[0], end: spec.bars[up[0]].i === node ? "i" : "j" };
}

/**
 * Căpriorul din planul unui cadru cu popă, dacă e prins rigid jos, ține el coama și împinge cu toată
 * forța în pană. Așezat pe pană și prins cu șuruburi poate luneca, iar coama o duc popa și grinda
 * transversală; la fel căpriorii de lângă el. Pune în model (`spec`, cel viu) lunecarea șuruburilor:
 * cea a șuruburilor alese sau, dacă ele n-ar duce împingerea, una mai mare, ca la un șurub ajuns la
 * capacitate, de cel mult `MAX_SLIP`. Lunecările puse de tine rămân. Întoarce câți căpriori lunecă.
 */
export async function letRaftersSlip(spec: StructureSpec, planner: () => JointPlanner, joints: JointState[]): Promise<number> {
  const ends = new Set<number>();
  /** Pe grup: rigiditatea cu care trece și cea cu care nu */
  const tried = new Map<string, { pass?: number; fail?: number; now?: number; done?: boolean }>();
  for (let pass = 0; pass < 7; pass++) {
    const pl = planner();
    const seats = (await pl.seats()).map((g) => ({ g, places: pl.openSeats(g).flatMap((l) => l.places) }));
    if (!seats.some((s) => s.places.some((x) => x.frame))) break;
    let changed = false;
    for (const { g, places } of seats) {
      if (!["eave", "over"].includes(g.input.spec.position) || g.input.spec.slope_deg < 1) continue;
      const mine = places.flatMap((x) => lowerEnd(spec, x.node, x.bars) ?? []).filter(({ k, end }) => {
        const b = spec.bars[k], ux = b[`end_${end}`]?.ux;
        return b.slip === end || ux === null || ux === undefined;
      });
      const t = tried.get(g.key) ?? {};
      tried.set(g.key, t);
      if (!mine.length || t.done) continue;
      const put = (ux: number) => {
        for (const { k, end } of mine) {
          const b = spec.bars[k];
          (b[`end_${end}`] ??= {}).ux = Math.round(ux * 100) / 100;
          b.slip = end;
          ends.add(k);
        }
        t.now = ux;
        changed = true;
      };
      if (t.now === undefined) {
        put(spec.bars[mine[0].k][`end_${mine[0].end}`]?.ux ?? FIRST_SLIP);
        continue;
      }
      const j = joints.find((x) => x.seat && x.from3d?.cover?.key === g.key) ?? pl.createSeat(g, 0);
      const r = await pl.seatResult(g, j);
      const fh = Math.max(0, ...r.cases.map((c) => Math.abs(c.fh)));
      if (r.max_utilization <= 1) {
        t.pass = t.now;
        // șuruburile alese sunt mai rigide decât s-a presupus: încă o încercare cu rigiditatea lor
        if (!t.fail && Math.abs(r.k_ser / t.now - 1) > 0.05) put(r.k_ser);
        else t.done = true;
      } else {
        t.fail = t.now;
        const softer = t.pass ?? t.now * 0.7;
        // la starea limită ultimă rigiditatea e 2/3 din Kser (EC5 2.2.2)
        const allowed = !!t.pass || fh / ((2 / 3) * softer) <= MAX_SLIP;
        if (allowed) put(softer);
        t.done = !!t.pass || !allowed;
      }
    }
    if (!changed) break;
  }
  return ends.size;
}

export class JointPlanner {
  private byKind = new Map<Node3dKind, Promise<JointGroup[]>>();
  /** `st` și `p`: copii simple (fără proxy) */
  constructor(private st: StructureState, private p: Project) {}

  groups(kind: Node3dKind = "plates"): Promise<JointGroup[]> {
    let g = this.byKind.get(kind);
    if (!g) {
      g = invoke<JointGroup[]>("structure3d_joints", { input: structureInput(this.st.spec, this.p.actions, this.p.snow, this.p.wind, seismicSite(this.p)), kind });
      this.byKind.set(kind, g);
    }
    return g;
  }

  private seatGroups?: Promise<SeatGroup[]>;
  /** Căpriorii așezați pe pane, pe grupuri de reazeme identice */
  seats(): Promise<SeatGroup[]> {
    return (this.seatGroups ??= structureSeats(this.st.spec, this.p.actions, this.p.snow, this.p.wind, seismicSite(this.p)));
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
  /** Rezultatul reazemului: cu șuruburile îmbinării date sau, dacă n-are, cu cele potrivite acum */
  async seatResult(g: SeatGroup, j: JointState): Promise<SeatReport> {
    const c = structuredClone(j);
    await this.writeSeat(g, this.openSeats(g), c, false);
    return analyzeSeat(c.seat!, g.input.actions);
  }
  createSeat(g: SeatGroup, n: number): JointState {
    const where = { eave: "", over: "", top: ", sus", ridge: ", la coamă" }[g.input.spec.position];
    return newJoint(`J${n} · ${role(g.names[0])} pe ${role(g.names[1]).toLowerCase()}${where} (${this.st.spec.name})`);
  }

  private critical = new Map<string, Promise<NodeCase[]>>();
  /** `quick` și `full` doar cu ipotezele care pot hotărî (vântul pe zone × noduri dă mii);
   *  `all` = verificarea finală, cu toate */
  private async utils(g: JointGroup, loads: JointLoads[]) {
    const [first, ...others] = setsOf(loads);
    const input = { actions: g.joint.input.actions, forces: first.forces, direct: [], others };
    const key = `${g.key} ${g.joint.input.spec.members.length} ${nodeList(loads.flatMap((l) => l.places), Infinity)}`;
    let few = this.critical.get(key);
    if (!few) {
      this.critical.set(key, (few = criticalCases(g.joint.input.spec, input)));
      // un calcul nereușit (sau oprit) nu se ține minte
      few.catch(() => this.critical.delete(key));
    }
    return { ...nodeUtils({ actions: null, forces: [], direct: await few }), all: nodeUtils(input).full };
  }

  /** Dimensionează un grup cu alcătuirea dată; `loads` = nodurile de care răspunde */
  async size(k: number, loads: JointLoads[], id: string): Promise<{ spec: NodeSpec; utilization: number; option: string }> {
    const opt = OPTIONS.find((o) => o.id === id)!;
    const g = (await this.groups(opt.kind))[k];
    const spec = structuredClone(g.joint.input.spec);
    const { quick, full, all } = await this.utils(g, loads);
    // piesele care trec una printre alta se prind între ele, fără placă
    if (opt.setup && spec.plate) applySetup(spec, opt.setup);
    const r = spec.plate?.perforated
      ? { utilization: (await fitPlate(spec, quick, full, 4)).utilization, spec }
      : await growFasteners(spec, quick, full);
    if (passes(r.utilization)) r.utilization = await all(r.spec).catch(orElse(Infinity));
    return { ...r, option: id };
  }

  /** Prima alcătuire care trece; dacă niciuna nu trece, cea mai puțin depășită */
  async auto(k: number, loads: JointLoads[]) {
    const g = (await this.groups())[k];
    let best: Awaited<ReturnType<JointPlanner["size"]>> | undefined;
    for (const id of !g.joint.input.spec.plate ? ["bolts"] : g.vertical ? AUTO.vertical : AUTO.sloped) {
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
    return full(j.node!.spec).catch(orElse(Infinity));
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
        ...notes.filter((n) => !/^(Nodul \d|Tijele sunt propuse)/.test(n)),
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
