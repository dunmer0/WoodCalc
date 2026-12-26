// Conectori din ETA-urile producătorilor: capacitățile caracteristice pe direcții, copiate din
// tabelele ETA (lemn ρk = 350 kg/m³). Fiecare variantă = produs + schemă de prindere + tipul tijelor.
import type { ConnectorKind } from "../types";

export type EtaFastener = "LBA" | "LBS50" | "LBS70" | "HBSP8" | "HBSPL8";
export const ETA_FASTENERS: Record<EtaFastener, { label: string; kind: "nail_ring" | "screw"; d: number; length: number; screw?: string }> = {
  LBA: { label: "cuie LBA Ø4×60", kind: "nail_ring", d: 4, length: 60 },
  LBS50: { label: "șuruburi LBS Ø5×50", kind: "screw", d: 5, length: 50, screw: "LBS Ø5" },
  LBS70: { label: "șuruburi LBS Ø5×70", kind: "screw", d: 5, length: 70, screw: "LBS Ø5" },
  HBSP8: { label: "șuruburi HBSP Ø8×80", kind: "screw", d: 8, length: 80, screw: "HBS Ø8" },
  HBSPL8: { label: "șuruburi HBSPL Ø8×100", kind: "screw", d: 8, length: 100, screw: "HBS Ø8" },
};

/** R_k pe direcție: [lemn / tije, oțel] (null = nedat în ETA). */
type Rk = number | null | [number | null, number | null];
/** undefined = direcția nu există la produs (ex. F2/F3 la ancorele de ridicare) */
type RkOpt = Rk | undefined;
export interface EtaCapacity { direction: string; r_k: number | null; r_k_steel: number | null }
export interface EtaConnector {
  id: string; brand: string; family: string; kind: ConnectorKind;
  model: string; variant: string; plate_t: number; dims: number[];
  fastener: EtaFastener; flanges: { name: string; count: number }[];
  capacities: EtaCapacity[]; eta: string; notes: string[];
}

const DIRS = ["F1 ridicare", "F2 lateral", "F3 lateral (sens opus)", "F4 spre colțar", "F5 dinspre colțar"];
const split = (r: Rk): [number | null, number | null] => (Array.isArray(r) ? r : [r, null]);

const NINO = "ETA-22/0089 din 28.01.2026";
const TITAN = "ETA-11/0496 din 07.05.2024";
const NOTE_LEN = "Pentru cuie / șuruburi mai scurte, ETA reduce R_k cu raportul capacităților (notele tabelelor).";
const NOTE_RIGID = "Prindere pe beton / oțel: ancorele se verifică separat, cu forța pe ancoră din ETA (factorii kt).";
const NOTE_DENS = "Valori pentru lemn cu ρk = 350 kg/m³.";

interface V {
  fam: string; model: string; variant: string; kind?: ConnectorKind; t: number; dims: number[];
  f: EtaFastener; n: [number, number | string]; caps: RkOpt[]; eta: string; tables: string; notes?: string[];
}
function make(v: V): EtaConnector {
  const fz = ETA_FASTENERS[v.f];
  const [nv, nh] = v.n;
  const rigid = typeof nh === "string";
  return {
    id: `${v.model}|${v.variant}|${v.f}`.replace(/\s+/g, "_"),
    brand: "Rothoblaas", family: v.fam, kind: v.kind ?? "angle_bracket",
    model: v.model, variant: v.variant, plate_t: v.t, dims: v.dims, fastener: v.f,
    flanges: [
      { name: `aripa verticală (${fz.label})`, count: nv },
      { name: rigid ? `aripa orizontală (${nh})` : `aripa orizontală (${fz.label})`, count: rigid ? 0 : (nh as number) },
    ],
    capacities: v.caps.flatMap((c, i) => (c === undefined ? [] : [{ direction: DIRS[i], r_k: split(c)[0], r_k_steel: split(c)[1] }])),
    eta: `${v.eta}, ${v.tables}`,
    notes: [NOTE_DENS, NOTE_LEN, ...(rigid ? [NOTE_RIGID] : []), ...(v.notes ?? [])],
  };
}
/** F2 și F3 au aceeași valoare (F2/3 din ETA). */
const c5 = (f1: Rk, f23: Rk, f4: Rk, f5: Rk): Rk[] => [f1, f23, f23, f4, f5];

// ---------------- NINO (ETA-22/0089) ----------------
const nino: EtaConnector[] = [];
{
  const D100 = [100, 78, 104], D150 = [77, 55, 146], D150S = [94, 55, 156], D200 = [197, 122, 104];
  const tt = "tab. B.1, B.7 (fără strat fonoizolant), B.9";
  const rg = "tab. B.4 (fără șaibă), B.8, B.11";
  const vgs = "Schema 1 are și șuruburi VGS Ø9, L ≥ 140 mm (altfel R_k se reduce cu L/140).";
  // [schema, nV, nH, LBA: F1, F2/3, F4, F5, LBS: F1, F2/3, F4, F5]
  const t100: [string, number, number, ...Rk[]][] = [
    ["1", 14, 13, 20.0, 38.1, 23.2, 1.8, 20.0, 18.5, 22.0, 1.8],
    ["2", 14, 13, 5.9, 17.2, 23.2, 1.8, 6.8, 9.5, 22.0, 1.8],
    ["3", 8, 13, null, 9.8, 7.4, 1.8, null, 9.1, 7.4, 1.8],
    ["4", 8, 13, null, 11.3, 23.2, 3.4, null, 9.5, 22.0, 3.4],
    ["5", 4, 13, null, 9.8, 9.2, 3.4, null, 9.0, 9.2, 3.4],
  ];
  for (const [p, nv, nh, ...r] of t100) {
    nino.push(make({ fam: "NINO", model: "NINO100100", variant: `schema ${p}, lemn pe lemn`, t: 2.5, dims: D100, f: "LBA", n: [nv, nh], caps: c5(r[0], r[1], r[2], r[3]), eta: NINO, tables: tt, notes: p === "1" ? [vgs] : [] }));
    nino.push(make({ fam: "NINO", model: "NINO100100", variant: `schema ${p}, lemn pe lemn`, t: 2.5, dims: D100, f: "LBS50", n: [nv, nh], caps: c5(r[4], r[5], r[6], r[7]), eta: NINO, tables: tt, notes: p === "1" ? [vgs] : [] }));
  }
  const r100: [string, number, ...Rk[]][] = [
    ["6", 14, 14.0, 18.1, 6.2, 1.1, 14.0, 7.2, 6.2, 1.1],
    ["7", 14, 14.0, 18.1, 23.2, 1.8, 14.0, 9.8, 22.0, 1.8],
    ["8", 8, null, 5.8, 3.8, 1.1, null, 4.9, 3.8, 1.1],
    ["9", 8, null, 7.8, 7.4, 1.8, null, 6.6, 7.4, 1.8],
    ["10", 8, null, 11.2, 14.4, 3.4, null, 9.4, 13.6, 3.4],
    ["11", 4, null, 9.3, 6.3, 1.8, null, 4.2, 5.9, 1.8],
    ["12", 4, null, 9.3, 9.2, 3.4, null, 6.3, 9.2, 3.4],
  ];
  for (const [p, nv, ...r] of r100) {
    nino.push(make({ fam: "NINO", model: "NINO100100", variant: `schema ${p}, pe beton / oțel`, t: 2.5, dims: D100, f: "LBA", n: [nv, "2 ancore"], caps: c5(r[0], r[1], r[2], r[3]), eta: NINO, tables: rg }));
    nino.push(make({ fam: "NINO", model: "NINO100100", variant: `schema ${p}, pe beton / oțel`, t: 2.5, dims: D100, f: "LBS50", n: [nv, "2 ancore"], caps: c5(r[4], r[5], r[6], r[7]), eta: NINO, tables: rg }));
  }
  const t150: [string, number, number, ...Rk[]][] = [
    ["1", 20, 11, 39.5, 38.1, 22.3, 2.5, 39.5, 27.6, 21.6, 2.5],
    ["2", 20, 11, 4.0, 15.5, 22.3, 2.5, 6.0, 13.1, 21.6, 2.5],
    ["3", 10, 11, 4.0, 13.3, 10.2, 2.5, 6.0, 12.3, 10.2, 2.5],
    ["4", 10, 11, 4.0, 15.5, 18.7, 4.8, 6.0, 13.1, 17.7, 4.8],
    ["5", 5, 11, 4.0, 12.7, 14.7, 4.8, 6.0, 11.2, 14.7, 4.8],
  ];
  for (const [p, nv, nh, ...r] of t150) {
    const notes = p === "1" ? ["Schema 1 are și 3 șuruburi VGS Ø9, L ≥ 140 mm; F1 fără strat fonoizolant (cu strat: 37,2 kN)."] : [];
    nino.push(make({ fam: "NINO", model: "NINO15080", variant: `schema ${p}, lemn pe lemn`, t: 2.5, dims: D150, f: "LBA", n: [nv, nh], caps: c5(r[0], r[1], r[2], r[3]), eta: NINO, tables: tt, notes }));
    nino.push(make({ fam: "NINO", model: "NINO15080", variant: `schema ${p}, lemn pe lemn`, t: 2.5, dims: D150, f: "LBS50", n: [nv, nh], caps: c5(r[4], r[5], r[6], r[7]), eta: NINO, tables: tt, notes }));
  }
  // pe beton: fără șaibă și cu șaiba NINOW15080 (diferă F1 și, la schema 6, F2/3 cu cuie)
  const r150: [string, number, ...Rk[]][] = [
    // LBA: F1, F1 șaibă, F2/3, F2/3 șaibă, F4, F5 | LBS: F1, F1 șaibă, F2/3, F4, F5
    ["6", 10, 14.7, 24.9, 21.1, 26.7, 8.7, 1.6, 14.7, 20.9, 7.9, 8.7, 1.6],
    ["7", 20, 14.7, 24.9, 21.3, 21.3, 22.3, 2.5, 14.7, 24.9, 17.9, 21.6, 2.5],
    ["8", 10, 14.7, 24.9, 11.0, 11.0, 10.2, 2.5, 14.7, 22.5, 9.3, 10.2, 2.5],
    ["9", 10, 14.7, 24.9, 15.7, 15.7, 18.7, 4.8, 14.7, 22.5, 13.2, 17.7, 4.8],
    ["10", 5, 13.3, 13.3, 9.3, 9.3, 8.4, 2.5, 11.3, 11.3, 6.0, 7.9, 2.5],
    ["11", 5, 13.3, 13.3, 10.0, 10.0, 11.6, 4.8, 11.3, 11.3, 8.5, 11.6, 4.8],
  ];
  for (const [p, nv, ...r] of r150) {
    const base = { fam: "NINO", model: "NINO15080", t: 2.5, dims: D150, n: [nv, "2 ancore"] as [number, string], eta: NINO };
    nino.push(make({ ...base, variant: `schema ${p}, pe beton / oțel`, f: "LBA", caps: c5(r[0], r[2], r[4], r[5]), tables: rg }));
    nino.push(make({ ...base, variant: `schema ${p}, pe beton / oțel, cu șaibă NINOW15080`, f: "LBA", caps: c5(r[1], r[3], r[4], r[5]), tables: "tab. B.4 (cu șaibă), B.8, B.11" }));
    nino.push(make({ ...base, variant: `schema ${p}, pe beton / oțel`, f: "LBS50", caps: c5(r[6], r[8], r[9], r[10]), tables: rg }));
    nino.push(make({ ...base, variant: `schema ${p}, pe beton / oțel, cu șaibă NINOW15080`, f: "LBS50", caps: c5(r[7], r[8], r[9], r[10]), tables: "tab. B.4 (cu șaibă), B.8, B.11" }));
  }
  // NINO15080S, șuruburi HBSPL Ø8×100
  nino.push(make({ fam: "NINO", model: "NINO15080S", variant: "schema 1, lemn pe lemn", t: 2.5, dims: D150S, f: "HBSPL8", n: [8, 5], caps: c5(49.9, 35.0, 18.9, 2.4), eta: NINO, tables: "tab. B.2, B.5, B.10" }));
  nino.push(make({ fam: "NINO", model: "NINO15080S", variant: "schema 2, lemn pe lemn", t: 2.5, dims: D150S, f: "HBSPL8", n: [4, 3], caps: c5(32.0, 25.8, 14.2, 2.4), eta: NINO, tables: "tab. B.2, B.5, B.10" }));
  const sNote = "F4 / F5: valoarea mai mică dintre CLT și lemn lamelat (tab. B.12).";
  nino.push(make({ fam: "NINO", model: "NINO15080S", variant: "schema 3, pe beton / oțel", t: 2.5, dims: D150S, f: "HBSPL8", n: [8, "2 ancore"], caps: c5(22.9, 41.3, 17.6, 2.3), eta: NINO, tables: "tab. B.3, B.6, B.12", notes: [sNote] }));
  nino.push(make({ fam: "NINO", model: "NINO15080S", variant: "schema 4, pe beton / oțel", t: 2.5, dims: D150S, f: "HBSPL8", n: [4, "2 ancore"], caps: c5(18.4, 22.6, 13.6, 1.4), eta: NINO, tables: "tab. B.3, B.6, B.12", notes: [sNote] }));
  // NINO100200
  nino.push(make({ fam: "NINO", model: "NINO100200", variant: "schema 1, lemn pe lemn", t: 3.0, dims: D200, f: "LBA", n: [21, 13], caps: c5(41.2, 26.7, 19.1, 2.6), eta: NINO, tables: tt, notes: [vgs] }));
  nino.push(make({ fam: "NINO", model: "NINO100200", variant: "schema 1, lemn pe lemn", t: 3.0, dims: D200, f: "LBS50", n: [21, 13], caps: c5(41.2, 18.7, 19.1, 2.6), eta: NINO, tables: tt, notes: [vgs] }));
  const r200: [string, number, ...Rk[]][] = [
    // F1 LBA/LBS, F1 șaibă LBA/LBS, F2/3 LBA (fără / cu șaibă), F2/3 LBS, F4, F5
    ["2T/2P", 14, 14.7, 14.7, 34.7, 29.3, 8.3, 11.6, 3.5, 2.1, 0.7],
    ["3T/3P", 21, 14.7, 14.7, 34.7, 34.7, 10.7, 10.7, 6.0, 2.6, 0.8],
    ["4T/4P", 21, 14.7, 14.7, 34.7, 34.7, 10.7, 10.7, 7.0, 3.4, 1.0],
    ["5T/5P", 21, 14.7, 14.7, 34.7, 34.7, 16.9, 16.9, 8.3, 4.9, 1.2],
    ["6T/6P", 21, 14.7, 14.7, 34.7, 34.7, 16.9, 16.9, 10.1, 8.5, 1.7],
    ["7T/7P", 21, 14.7, 14.7, 34.7, 34.7, 16.9, 16.9, 13.2, 19.1, 2.6],
  ];
  for (const [p, nv, ...r] of r200) {
    const base = { fam: "NINO", model: "NINO100200", t: 3.0, dims: D200, eta: NINO, n: [nv, "4 ancore (T) sau 2 (P)"] as [number, string] };
    nino.push(make({ ...base, variant: `schema ${p}, pe beton / oțel`, f: "LBA", caps: c5(r[0], r[4], r[7], r[8]), tables: rg }));
    nino.push(make({ ...base, variant: `schema ${p}, pe beton / oțel, cu șaibă NINOW100200`, f: "LBA", caps: c5(r[2], r[5], r[7], r[8]), tables: "tab. B.4 (cu șaibă), B.8, B.11" }));
    nino.push(make({ ...base, variant: `schema ${p}, pe beton / oțel`, f: "LBS50", caps: c5(r[1], r[6], r[7], r[8]), tables: rg }));
    nino.push(make({ ...base, variant: `schema ${p}, pe beton / oțel, cu șaibă NINOW100200`, f: "LBS50", caps: c5(r[3], r[6], r[7], r[8]), tables: "tab. B.4 (cu șaibă), B.8, B.11" }));
  }
}

// ---------------- WKR, ancore de ridicare (ETA-22/0089) ----------------
const wkr: EtaConnector[] = [];
{
  // [model, înălțime, t, schema, kt, F1 LBA, F1 LBS, F4 LBA, F4 LBS, F5 LBA, F5 LBS, Fhead (B.14) sau null]
  const rows: [string, number, number, string, number, number, number, number, number, number, number, number | null][] = [
    ["WKR9530", 95, 3.0, "1", 1.05, 15.0, 13.3, 14.7, 14.1, 2.6, 3.4, 26],
    ["WKR13535", 135, 3.5, "1", 1.05, 28.3, 24.6, 18.3, 17.2, 2.6, 3.6, 26],
    ["WKR21535", 215, 3.5, "1", 1.1, 47.0, 40.3, 23.0, 21.1, 2.6, 3.6, 26],
    ["WKR28535", 285, 3.5, "2", 1.1, 57.6, 49.3, 25.6, 23.4, 2.6, 3.6, 26],
    ["WKR41035", 410, 3.5, "1", 1.45, 45.3, 38.3, 22.3, 20.6, 0.43, 0.43, null],
    ["WKR53035", 530, 3.5, "1", 1.45, 42.6, 36.0, 21.7, 20.0, 0.33, 0.33, 26],
  ];
  for (const [m, h, t, p, kt, a1, b1, a4, b4, a5, b5, fh] of rows) {
    const steel = fh ? Math.round((fh / kt) * 10) / 10 : null;
    const notes = [
      `Ancora M12 primește kt·F1, kt = ${kt}: N_ancoră = ${kt}·F1 ≤ Fax,Rk al ancorei (de verificat la ancoră).`,
      steel ? `R_k,oțel la F1 = Fhead,Rk / kt = ${fh} / ${kt} (cap de ancoră M12 fără șaibă, fără rost, tab. B.14).` : "Pentru acest model ETA nu dă Fhead,Rk în tab. B.14: completează limita ancorei.",
      "F4 = min(valoarea din tabel; Fvh,Rk al ancorei): forfecarea în ancoră se verifică separat.",
      "Fără rost între lemn și beton (cu rost: F1 ≤ 19 kN, kt = 1,0).",
    ];
    for (const [f, f1, f4, f5] of [["LBA", a1, a4, a5], ["LBS50", b1, b4, b5]] as [EtaFastener, number, number, number][]) {
      wkr.push(make({
        fam: "WKR (ancore de ridicare)", model: m, variant: `schema ${p}, pe beton`, kind: "other", t, dims: [h, 85, 65], f,
        n: [0, "1 ancoră M12"], caps: [[f1, steel], undefined, undefined, f4, f5], eta: NINO, tables: "tab. B.13, B.14, B.17, B.19", notes,
      }));
    }
  }
}

// ---------------- TITAN (ETA-11/0496) ----------------
const titan: EtaConnector[] = [];
{
  const T = (model: string, variant: string, dims: number[], f: EtaFastener, n: [number, number | string], caps: Rk[], tables: string, notes: string[] = [], t = 3.0) =>
    titan.push(make({ fam: "TITAN", model, variant, t, dims, f, n, caps, eta: TITAN, tables, notes }));
  const ttb = "tab. B.3, B.4, B.9, B.10";
  // TTN, lemn pe lemn
  T("TTN160", "lemn pe lemn", [120, 93, 160], "LBA", [24, 24], c5(null, 19.3, null, null), "tab. B.4");
  T("TTN160", "lemn pe lemn", [120, 93, 160], "LBS50", [24, 24], c5(null, 24.0, null, null), "tab. B.4");
  T("TTN200", "lemn pe lemn", [120, 93, 200], "LBA", [30, 30], c5(null, 28.0, null, null), "tab. B.4");
  T("TTN200", "lemn pe lemn", [120, 93, 200], "LBS50", [30, 30], c5(null, 34.7, null, null), "tab. B.4");
  T("TTN240", "lemn pe lemn", [120, 93, 240], "LBA", [36, 36], c5(7.37, 51.3, [23.8, 31.1], [7.26, 3.41]), ttb);
  T("TTN240", "lemn pe lemn", [120, 93, 240], "LBS50", [36, 36], c5(16.2, 46.7, [23.8, 31.1], [7.26, 3.41]), ttb);
  // TTS, șuruburi HBSP Ø8×80
  T("TTS140", "lemn pe lemn", [130, 130, 140], "HBSP8", [8, 8], c5(null, 10.7, null, null), "tab. B.4");
  T("TTS195", "lemn pe lemn", [130, 130, 195], "HBSP8", [11, 11], c5(null, 17.1, null, null), "tab. B.4");
  T("TTS240", "lemn pe lemn", [130, 130, 240], "HBSP8", [14, 14], c5(10.3, 60.0, [20.7, 20.9], [16.8, 4.24]), ttb);
  // TTF200 (complet și scheme parțiale)
  for (const [p, n, a23, b23, f4] of [["completă", 30, 48.9, 55.1, 29.7], ["4", 25, 42.7, 41.0, 29.7], ["3", 15, 28.8, 36.3, 29.4], ["2", 10, 20.8, 20.0, 20.4]] as [string, number, number, number, number][]) {
    const v = p === "completă" ? "schema completă, lemn pe lemn" : `schema ${p}, lemn pe lemn`;
    T("TTF200", v, [71, 71, 200], "LBA", [n, n], c5(null, a23, f4, [6.4, 9.5]), "tab. B.4, B.9, B.10");
    T("TTF200", v, [71, 71, 200], "LBS70", [n, n], c5(null, b23, f4, [19.3, 9.5]), "tab. B.4, B.9, B.10");
  }
  // TTV240 cu șuruburi VGS Ø11 în aripa orizontală
  for (const [p, nv, nh, vgs, f1, a23, b23, f4] of [
    ["1", 36, 30, "5 VGS Ø11×200", 101, 68.8, 73.1, 47.6], ["2", 36, 30, "2 VGS Ø11×200", 51.8, 59.7, 59.7, 40.7],
    ["3", 24, 24, "5 VGS Ø11×150", 64.5, 61.8, 65.8, 47.0], ["4", 24, 24, "2 VGS Ø11×150", 51.3, 51.5, 51.5, 47.0],
  ] as [string, number, number, string, number, number, number, number][]) {
    const notes = [`Aripa orizontală: ${nh} tije + ${vgs}.`];
    T("TTV240", `schema ${p}, lemn pe lemn`, [120, 93, 240], "LBA", [nv, nh], c5(f1, a23, f4, [7.7, 8.3]), ttb, notes, 4.0);
    T("TTV240", `schema ${p}, lemn pe lemn`, [120, 93, 240], "LBS70", [nv, nh], c5(f1, b23, f4, [23.2, 8.3]), ttb, notes, 4.0);
  }
  // TCN / TCS / TCF pe beton sau oțel (2 ancore). F1 lemn = n·Fv,Rk din tab. B.1.
  const f1Note = "F1 lemn = n·Fv,Rk pe tijă (tab. B.1), cu n_ef = n (forța ⊥ pe fibre); în lungul fibrelor ia n_ef din EC5 8.3.1.1.";
  const fv = { LBA: 2.66, LBS50: 2.27, LBS70: 2.56, HBSP8: 3.77, HBSPL8: 0 } as Record<EtaFastener, number>;
  const r1 = (n: number, f: EtaFastener) => Math.round(n * fv[f] * 10) / 10;
  const tcb = "tab. B.1, B.7, B.9, B.10";
  T("TCN160", "pe beton / oțel", [120, 103, 160], "LBS50", [24, "2 ancore"], c5(null, 18.1, null, null), "tab. B.7");
  for (const [m, w, n, s1, a23, b23, f4, f5] of [
    ["TCN200", 200, 30, 11.8, 30.5, 26.5, [20.9, 22.4], [6.64, 2.74]], ["TCN240", 240, 36, 14.1, 41.7, 36.3, [24.1, 26.9], [8.02, 3.28]],
  ] as [string, number, number, number, number, number, Rk, Rk][]) {
    const dims = [120, w === 240 ? 123 : 103, w];
    T(m, "pe beton / oțel", dims, "LBA", [n, "2 ancore"], c5([r1(n, "LBA"), s1], a23, f4, f5), tcb, [f1Note]);
    T(m, "pe beton / oțel", dims, "LBS50", [n, "2 ancore"], c5([r1(n, "LBS50"), s1], b23, f4, f5), tcb, [f1Note]);
  }
  // scheme parțiale TCN
  for (const [m, w, p, n, a23, b23, f4, f5] of [
    ["TCN200", 200, "4", 25, 24.0, 20.4, null, null], ["TCN200", 200, "3", 20, 18.8, 16.0, null, null],
    ["TCN200", 200, "2", 15, 13.2, 11.2, [20.7, 24.3], [3.6, 1.58]], ["TCN200", 200, "1", 10, 8.8, 7.48, null, null],
    ["TCN240", 240, "4", 30, 33.1, 28.2, null, null], ["TCN240", 240, "3", 24, 25.9, 22.1, null, null],
    ["TCN240", 240, "2", 18, 18.4, 15.6, [23.9, 29.1], [4.33, 1.89]], ["TCN240", 240, "1", 12, 12.2, 10.4, null, null],
  ] as [string, number, string, number, number, number, Rk, Rk][]) {
    const dims = [120, w === 240 ? 123 : 103, w];
    const s1 = w === 240 ? 14.1 : 11.8;
    T(m, `schema ${p}, pe beton / oțel`, dims, "LBA", [n, "2 ancore"], c5([r1(n, "LBA"), s1], a23, f4, f5), tcb, [f1Note]);
    T(m, `schema ${p}, pe beton / oțel`, dims, "LBS50", [n, "2 ancore"], c5([r1(n, "LBS50"), s1], b23, f4, f5), tcb, [f1Note]);
  }
  // cu șaiba TCW (oțel S235)
  const wNote = "Cu șaiba TCW din S235 (cu S355: R_k,oțel mai mare, tab. B.1); F4 / F5 nu sunt date în ETA pentru varianta cu șaibă.";
  T("TCN200", "pe beton, cu șaibă TCW200", [120, 103, 200], "LBA", [30, "2 ancore"], c5([r1(30, "LBA"), 45.7], 56.7, null, null), "tab. B.1, B.6", [f1Note, wNote]);
  T("TCN200", "pe beton, cu șaibă TCW200", [120, 103, 200], "LBS50", [30, "2 ancore"], c5([r1(30, "LBS50"), 45.7], 66.4, null, null), "tab. B.1, B.6", [f1Note, wNote]);
  T("TCN240", "pe beton, cu șaibă TCW240", [120, 123, 240], "LBA", [36, "2 ancore"], c5([r1(36, "LBA"), 69.8], 70.5, null, null), "tab. B.1, B.6", [f1Note, wNote]);
  T("TCN240", "pe beton, cu șaibă TCW240", [120, 123, 240], "LBS50", [36, "2 ancore"], c5([r1(36, "LBS50"), 69.8], 82.6, null, null), "tab. B.1, B.6", [f1Note, wNote]);
  // TCS, șuruburi HBSP Ø8×80
  T("TCS140", "pe beton / oțel", [130, 103, 140], "HBSP8", [8, "2 ancore"], c5(null, 10.7, null, null), "tab. B.7");
  T("TCS195", "pe beton / oțel", [130, 103, 195], "HBSP8", [11, "2 ancore"], c5(null, 17.1, null, null), "tab. B.7");
  T("TCS240", "schema completă, pe beton / oțel", [130, 123, 240], "HBSP8", [14, "2 ancore"], c5([r1(14, "HBSP8"), 16.2], 70.3, [21.1, 18.1], [17.1, 4.3]), tcb, [f1Note]);
  T("TCS240", "schema parțială, pe beton / oțel", [130, 123, 240], "HBSP8", [9, "2 ancore"], c5([r1(9, "HBSP8"), 16.2], 36.1, null, null), "tab. B.1, B.7", [f1Note]);
  T("TCS240", "pe beton, cu șaibă TCW240", [130, 123, 240], "HBSP8", [14, "2 ancore"], c5([r1(14, "HBSP8"), 75.9], 85.9, null, null), "tab. B.1, B.6", [f1Note, "F4 / F5 nu sunt date în ETA pentru varianta cu șaibă."]);
  // TCF200
  for (const [p, n, a23, b23, f4] of [["completă", 30, 48.9, 51.8, 18.6], ["4", 25, 42.7, 41.0, 18.6], ["3", 15, 28.7, 27.7, 18.6], ["2", 10, 20.8, 20.0, 11.0], ["1", 10, 17.2, 27.5, 6.8]] as [string, number, number, number, number][]) {
    const v = p === "completă" ? "schema completă, pe beton / oțel" : `schema ${p}, pe beton / oțel`;
    T("TCF200", v, [71, 103, 200], "LBA", [n, "2 ancore"], c5(null, a23, f4, [6.4, 9.5]), "tab. B.7, B.9, B.10");
    T("TCF200", v, [71, 103, 200], "LBS70", [n, "2 ancore"], c5(null, b23, f4, [19.3, 9.5]), "tab. B.7, B.9, B.10");
  }
}

export const ETA_CONNECTORS: EtaConnector[] = [...nino, ...wkr, ...titan];
export const etaLabel = (c: EtaConnector) => `${c.model} · ${c.variant} · ${ETA_FASTENERS[c.fastener].label}`;
