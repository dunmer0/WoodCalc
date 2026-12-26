// Șuruburi Rothoblaas din ETA-11/0030 (18.01.2022): geometria din Anexa A (desene), parametrii
// mecanici din secțiunea 3 (My,k, ftens,k, fax,k = 11,7 N/mm² și fhead,k = 10,5 N/mm² la ρa = 350 kg/m³).
import type { Fastener } from "../types";

export const SCREW_ETA = "ETA-11/0030 din 18.01.2022";

interface Head { label: string; dk: number }
export interface EtaScrew {
  id: string; family: string; d: number; d_core: number; heads: Head[];
  L: [number, number]; LG: [number, number] | null; my_k: number; f_tens_k: number; page: string;
}

/** My,k [Nm] și ftens,k [kN] pentru oțel carbon (HBS, HBSP, TBS, LBS, VGS, VGZ). */
const CS: Record<number, [number, number]> = {
  3.5: [2.1, 3.8], 4.5: [4.1, 6.4], 5: [5.4, 7.9], 5.3: [9.2, 11.0], 5.6: [10.6, 12.3], 6: [9.5, 11.3],
  7: [14.2, 15.4], 8: [20.1, 20.1], 9: [27.2, 25.4], 10: [35.8, 31.4], 11: [45.9, 38.0], 12: [48.0, 33.9], 13: [70.9, 53.0],
};
/** Variantele „H” (oțel cu rezistență mare: HBSH, LBSH, VGZH, VGSH). */
const HS: Record<number, [number, number]> = { 5: [9.0, 11.5], 6: [15.8, 18.0], 8: [33.4, 32.0] };

const CSK = "cap înecat";
const LW = "cap cu șaibă";
const CY = "cap cilindric";

function s(family: string, d: number, d_core: number, heads: Head[], L: [number, number], LG: [number, number] | null, page: string, h = false): EtaScrew {
  const [my_k, f_tens_k] = (h ? HS : CS)[d];
  return { id: `${family} Ø${d}`, family, d, d_core, heads, L, LG, my_k, f_tens_k, page };
}

export const ETA_SCREWS: EtaScrew[] = [
  // filet parțial (HBS / HBSP / SCH …), Anexa A.02–A.09
  s("HBS", 3.5, 2.25, [{ label: CSK, dk: 7 }], [20, 50], [14, 24], "A.02"),
  s("HBS", 4.5, 2.8, [{ label: CSK, dk: 9 }, { label: "cap înecat 60° mic", dk: 7.5 }], [25, 80], [18, 40], "A.04"),
  s("HBS", 5, 3.4, [{ label: CSK, dk: 10 }, { label: "cap înecat 60° mic", dk: 8.5 }], [30, 120], [20, 60], "A.05"),
  s("HBS", 6, 3.95, [{ label: CSK, dk: 12 }], [40, 300], [24, 100], "A.06"),
  s("HBS", 8, 5.4, [{ label: CSK, dk: 14.5 }], [40, 600], [32, 130], "A.07"),
  s("HBS", 10, 6.4, [{ label: CSK, dk: 18.25 }], [60, 600], [40, 150], "A.08"),
  s("HBS", 12, 6.8, [{ label: CSK, dk: 20.75 }], [80, 600], [48, 160], "A.09"),
  // cap cu șaibă (TBS / TLL), aceleași pagini
  s("TBS", 6, 3.95, [{ label: LW, dk: 15.5 }], [40, 300], [24, 100], "A.06"),
  s("TBS", 8, 5.4, [{ label: `${LW} 19`, dk: 19 }, { label: `${LW} 22`, dk: 22 }, { label: `${LW} 24,5 (MAX)`, dk: 24.5 }], [40, 600], [32, 130], "A.07"),
  s("TBS", 10, 6.4, [{ label: LW, dk: 25 }], [60, 600], [40, 150], "A.08"),
  s("TBS", 12, 6.8, [{ label: LW, dk: 29 }], [80, 600], [48, 160], "A.09"),
  // oțel cu rezistență mare
  s("HBSH", 6, 4.5, [{ label: CSK, dk: 12 }], [80, 160], [24, 90], "A.06 (RBH)", true),
  s("HBSH", 8, 5.9, [{ label: CSK, dk: 14.5 }], [120, 520], [32, 100], "A.07 (RBH)", true),
  // pentru plăci metalice (LBS / LBSH), cap cilindric sub placă
  s("LBS", 5, 3.0, [{ label: "cap pentru plăci", dk: 7.8 }], [25, 70], [20, 66], "A.10"),
  s("LBSH", 5, 3.48, [{ label: "cap pentru plăci", dk: 7.8 }], [25, 70], [20, 66], "A.10 (RBPH)", true),
  s("LBS", 7, 4.4, [{ label: "cap pentru plăci", dk: 11 }], [50, 100], [28, 95], "A.11"),
  // filet total (VGZ cap cilindric / VGS cap înecat), Anexa A.12–A.17
  s("VGZ / VGS", 5.3, 3.6, [{ label: `${CSK} (VGS)`, dk: 11 }, { label: `${CY} (VGZ)`, dk: 8 }], [60, 120], null, "A.12"),
  s("VGZ / VGS", 5.6, 3.8, [{ label: `${CSK} (VGS)`, dk: 11 }, { label: `${CY} (VGZ)`, dk: 8 }], [60, 160], null, "A.13"),
  s("VGZ / VGS", 7, 4.6, [{ label: `${CSK} (VGS)`, dk: 13 }, { label: `${CY} (VGZ)`, dk: 9.5 }], [60, 400], null, "A.14"),
  s("VGZ / VGS", 9, 5.9, [{ label: `${CSK} (VGS)`, dk: 16 }, { label: `${CY} (VGZ)`, dk: 11.5 }], [100, 520], null, "A.15"),
  s("VGZ / VGS", 11, 6.6, [{ label: `${CSK} (VGS)`, dk: 19.3 }, { label: `${CY} (VGZ)`, dk: 13.5 }], [60, 600], null, "A.16"),
  s("VGZ / VGS", 13, 8.0, [{ label: `${CSK} (VGS)`, dk: 22 }, { label: `${CY} (VGZ)`, dk: 15.5 }], [75, 1200], null, "A.17"),
  s("VGZH / VGSH", 8, 5.9, [{ label: `${CY} (VGZH)`, dk: 11.5 }, { label: `${CSK} (VGSH)`, dk: 14.5 }], [100, 320], null, "A.19", true),
];

export const etaScrew = (id: string | null | undefined) => ETA_SCREWS.find((x) => x.id === id);

/**
 * Tija din catalog, la lungimea `length` (limitată la gama din ETA). La filet parțial lungimea filetată
 * implicită e 0,6·L, limitată la LG din ETA; la filet total e toată lungimea.
 */
export function screwFromEta(sc: EtaScrew, length: number, headIdx = 0, keep?: Fastener): Fastener {
  const L = Math.min(Math.max(length, sc.L[0]), sc.L[1]);
  const lg = sc.LG ? Math.min(Math.max(Math.round(0.6 * L), sc.LG[0]), sc.LG[1], L) : L;
  const head = sc.heads[Math.min(headIdx, sc.heads.length - 1)];
  return {
    kind: "screw", d: sc.d, length: L, f_u: 1000, predrilled: keep?.predrilled ?? false,
    d_core: sc.d_core, thread_length: lg, head_d: head.dk,
    f_ax_k: 11.7, f_head_k: sc.d === 8 && head.dk >= 24 ? 15 : 10.5, rho_a: 350,
    m_y_k_nm: sc.my_k, f_tens_k_kn: sc.f_tens_k, eta_screw: `${sc.id} · ${head.label}`,
  };
}
