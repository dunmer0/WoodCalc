// Modelul IFC al arhitectului ca fundal: triunghiurile fiecărui element (web-ifc) și muchiile lui
// vizibile, grupate pe tip de element și pe nivel. Rulează în `ifc.worker.ts`.
import * as WebIFC from "web-ifc";
import type { V3 } from "../structure/structure3d";
import { GeoBuilder } from "./build";
import type { BackdropGeo } from "./types";

/** Numele tipurilor în listă; ce nu e aici rămâne cu numele din IFC */
const TYPES: Record<string, string> = {
  IFCWALL: "Pereți", IFCWALLSTANDARDCASE: "Pereți", IFCWALLELEMENTEDCASE: "Pereți", IFCCURTAINWALL: "Pereți cortină",
  IFCSLAB: "Plăci și planșee", IFCSLABSTANDARDCASE: "Plăci și planșee", IFCROOF: "Acoperiș", IFCCOVERING: "Finisaje",
  IFCCOLUMN: "Stâlpi", IFCCOLUMNSTANDARDCASE: "Stâlpi", IFCBEAM: "Grinzi", IFCBEAMSTANDARDCASE: "Grinzi", IFCMEMBER: "Bare", IFCMEMBERSTANDARDCASE: "Bare",
  IFCPLATE: "Panouri", IFCWINDOW: "Ferestre", IFCDOOR: "Uși", IFCSTAIR: "Scări", IFCSTAIRFLIGHT: "Scări", IFCRAMP: "Rampe", IFCRAMPFLIGHT: "Rampe",
  IFCRAILING: "Balustrade", IFCFOOTING: "Fundații", IFCPILE: "Fundații", IFCFURNISHINGELEMENT: "Mobilier", IFCFURNITURE: "Mobilier",
  IFCSITE: "Teren", IFCGEOGRAPHICELEMENT: "Teren", IFCBUILDINGELEMENTPROXY: "Alte elemente", IFCCHIMNEY: "Coșuri", IFCSANITARYTERMINAL: "Obiecte sanitare",
  IFCFLOWTERMINAL: "Instalații", IFCFLOWSEGMENT: "Instalații", IFCFLOWFITTING: "Instalații",
};

const ref = (x: unknown): number[] => (Array.isArray(x) ? x.flatMap(ref) : x && typeof x === "object" && "value" in x ? [Number((x as { value: unknown }).value)] : []);

export async function parseIfc(data: Uint8Array, wasmUrl: string | null, progress?: (done: number, total: number) => void): Promise<BackdropGeo> {
  if (!new TextDecoder("latin1").decode(data.subarray(0, 200)).includes("ISO-10303-21")) throw new Error("Fișierul nu pare un IFC (lipsește antetul STEP). Arhivele .ifczip se dezarhivează întâi.");
  const api = new WebIFC.IfcAPI();
  await api.Init(wasmUrl ? () => wasmUrl : undefined, true);
  const id = api.OpenModel(data, { COORDINATE_TO_ORIGIN: false, CIRCLE_SEGMENTS: 16 });
  if (id < 0) throw new Error("Modelul IFC nu se poate citi (schemă necunoscută).");
  try {
    const lines = (t: number) => { const v = api.GetLineIDsWithType(id, t, true); return Array.from({ length: v.size() }, (_, k) => v.get(k)); };
    // metri pe unitatea de lungime a fișierului, pentru cotele nivelurilor
    const unit = lengthUnit(api, id);
    // nivelurile, în ordinea cotelor
    const st = lines(WebIFC.IFCBUILDINGSTOREY).map((e) => {
      const l = api.GetLine(id, e), z = Number(l.Elevation?.value);
      return { e, name: String(l.Name?.value ?? l.LongName?.value ?? `Nivel #${e}`), z: Number.isFinite(z) ? z * unit : null };
    }).sort((a, b) => (a.z ?? 0) - (b.z ?? 0));
    const seen = new Map<string, number>();
    for (const s of st) { const n = (seen.get(s.name) ?? 0) + 1; seen.set(s.name, n); if (n > 1) s.name += ` (${n})`; }
    const levelOf = new Map(st.map((s, k) => [s.e, k]));
    const up = new Map<number, number>();
    for (const e of lines(WebIFC.IFCRELCONTAINEDINSPATIALSTRUCTURE)) { const l = api.GetLine(id, e), [s] = ref(l.RelatingStructure); for (const o of ref(l.RelatedElements)) up.set(o, s); }
    for (const e of lines(WebIFC.IFCRELAGGREGATES)) { const l = api.GetLine(id, e), [s] = ref(l.RelatingObject); for (const o of ref(l.RelatedObjects)) if (!up.has(o)) up.set(o, s); }
    // ferestrele și ușile fără nivel îl iau de la peretele lor (gol → perete)
    for (const e of lines(WebIFC.IFCRELVOIDSELEMENT)) { const l = api.GetLine(id, e); up.set(ref(l.RelatedOpeningElement)[0], ref(l.RelatingBuildingElement)[0]); }
    for (const e of lines(WebIFC.IFCRELFILLSELEMENT)) { const l = api.GetLine(id, e), o = ref(l.RelatedBuildingElement)[0]; if (!up.has(o)) up.set(o, ref(l.RelatingOpeningElement)[0]); }
    const level = (o: number): number => { let x: number | undefined = o; for (let k = 0; k < 20 && x !== undefined; k++) { const q = levelOf.get(x); if (q !== undefined) return q; x = up.get(x); } return -1; };

    const out = new GeoBuilder();
    const skipTypes = new Set(["IFCSPACE", "IFCOPENINGELEMENT", "IFCOPENINGSTANDARDCASE", "IFCGRID", "IFCANNOTATION", "IFCVIRTUALELEMENT"]);
    api.StreamAllMeshes(id, (mesh, k, total) => {
      if (progress && k % 100 === 0) progress(k, total);
      const type = String(api.GetNameFromTypeCode(api.GetLineType(id, mesh.expressID))).toUpperCase();
      if (skipTypes.has(type)) return;
      const layer = out.layer(TYPES[type] ?? type.replace(/^IFC/, "").toLowerCase().replace(/^./, (c) => c.toUpperCase()));
      const lv = level(mesh.expressID);
      for (let i = 0; i < mesh.geometries.size(); i++) {
        const pg = mesh.geometries.get(i), g = api.GetGeometry(id, pg.geometryExpressID);
        const v = api.GetVertexArray(g.GetVertexData(), g.GetVertexDataSize()), ix = api.GetIndexArray(g.GetIndexData(), g.GetIndexDataSize());
        addMesh(out, layer, lv, v, ix, pg.flatTransformation, pg.color.w < 0.99);
        g.delete();
      }
    });
    const geo = out.finish(st.map(({ name, z }) => ({ name, z })));
    if (!geo.tri.length) throw new Error("Modelul IFC nu are elemente cu geometrie 3D.");
    return { ...geo, flat: false };
  } finally {
    api.CloseModel(id);
  }
}

const PREFIX: Record<string, number> = { MILLI: 1e-3, CENTI: 1e-2, DECI: 0.1, DECA: 10, HECTO: 100, KILO: 1000 };
function lengthUnit(api: WebIFC.IfcAPI, id: number): number {
  const a = api.GetLineIDsWithType(id, WebIFC.IFCUNITASSIGNMENT);
  if (!a.size()) return 1;
  for (const u of ref(api.GetLine(id, a.get(0)).Units)) {
    const l = api.GetLine(id, u);
    if (l.UnitType?.value !== "LENGTHUNIT") continue;
    if (!l.ConversionFactor) return PREFIX[String(l.Prefix?.value ?? "")] ?? 1;
    const f = api.GetLine(id, ref(l.ConversionFactor)[0]), si = api.GetLine(id, ref(f.UnitComponent)[0]);
    return Number(f.ValueComponent?.value ?? 1) * (PREFIX[String(si.Prefix?.value ?? "")] ?? 1);
  }
  return 1;
}

/** Un corp: vârfurile sudate, triunghiurile și muchiile la care fețele fac un unghi (sau care sunt margini) */
function addMesh(out: GeoBuilder, layer: number, level: number, v: Float32Array, ix: Uint32Array, m: number[], glass: boolean) {
  const b = out.bucket(layer, level, glass ? "#9cc3dd" : null);
  const ids = new Map<string, number>(), at: number[] = [], P: V3[] = [];
  for (let k = 0; k < v.length; k += 6) {
    const x = v[k], y = v[k + 1], z = v[k + 2];
    const key = `${Math.round(x * 1e4)},${Math.round(y * 1e4)},${Math.round(z * 1e4)}`;
    let q = ids.get(key);
    if (q === undefined) {
      q = P.length;
      ids.set(key, q);
      const X = m[0] * x + m[4] * y + m[8] * z + m[12], Y = m[1] * x + m[5] * y + m[9] * z + m[13], Z = m[2] * x + m[6] * y + m[10] * z + m[14];
      // web-ifc dă Y în sus; în model Z e în sus
      P.push([X, -Z, Y]);
    }
    at.push(q);
  }
  const base = P.map((p) => out.point(p[0], p[1], p[2]));
  const edges = new Map<number, { a: number; b: number; n: V3; keep: boolean }>();
  for (let k = 0; k + 2 < ix.length; k += 3) {
    const t = [at[ix[k]], at[ix[k + 1]], at[ix[k + 2]]];
    if (t[0] === t[1] || t[1] === t[2] || t[0] === t[2]) continue;
    const [A, B, C] = t.map((q) => P[q]);
    const e1 = [B[0] - A[0], B[1] - A[1], B[2] - A[2]], e2 = [C[0] - A[0], C[1] - A[1], C[2] - A[2]];
    const n: V3 = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]], L = Math.hypot(...n);
    if (L < 1e-12) continue;
    n[0] /= L; n[1] /= L; n[2] /= L;
    b.tri.push(base[t[0]], base[t[1]], base[t[2]]);
    for (let q = 0; q < 3; q++) {
      const i = Math.min(t[q], t[(q + 1) % 3]), j = Math.max(t[q], t[(q + 1) % 3]), key = i * P.length + j, o = edges.get(key);
      if (!o) edges.set(key, { a: i, b: j, n, keep: true });
      // muchia dintre două fețe în același plan (diagonala unei fețe) nu se desenează
      else o.keep = Math.abs(o.n[0] * n[0] + o.n[1] * n[1] + o.n[2] * n[2]) < 0.94;
    }
  }
  for (const e of edges.values()) if (e.keep) b.seg.push(base[e.a], base[e.b]);
}
