// Vederea 3D a structurii: ce se poate alege, uneltele, punctele prinse și culorile lor.
import * as THREE from "three";
import type { BackdropSnapKind } from "../../backdrop/scene";
import { utilClass } from "../../types";
import type { V3 } from "../structure3d";

export type Pick = { kind: "node" | "bar" | "surface" | "wall" | "deck"; index: number;
  /** Piesa peretelui deschis (WallPiece.id); "" = perete deschis, fără piesă aleasă */ part?: string };
export type Tool = "select" | "bar" | "node" | "box" | "surface" | "load" | "post" | "beam" | "brace" | "move" | "copy" | "rotate" | "mirror" | "roof" | "fill" | "stretch" | "extend" | "trim" | "measure" | "opening" | "wall" | "deck";
/** Prinderile în plus (pe lângă nod, grilă, mijloc și punct pe bară) */
export type Snaps = { perp: boolean; par: boolean; ext: boolean; bg: boolean };
/** Planul de lucru: orizontal la z = value, sau vertical la x = value / y = value */
export type WorkPlane = { kind: "z" | "x" | "y"; value: number };
/** Un punct prins: un nod existent, un punct pe o bară (t de la nodul i) sau un punct liber */
export type SnapPoint = { p: V3; node?: number; bar?: { index: number; t: number }; kind: "node" | "grid" | "mid" | "onbar" | "free" | "perp" | "par" | "ext" | "wall" | BackdropSnapKind; ref?: number };
/** Un punct cerut utilizatorului (`pickPoints`): textul de ajutor; `bg` = doar de pe fundalul cu id-ul dat, `not` = nu de pe el */
export type PickStep = { text: string; bg?: string; not?: string };
export type Display = "section" | "util" | "n" | "my" | "mz" | "vz" | "vy" | "deformed";

/** Uneltele care desenează bare în lanț */
export const chainTool = (t: Tool) => t === "bar" || t === "beam" || t === "wall";
/** Uneltele care transformă selecția cu click-uri */
export const xfTool = (t: Tool) => t === "move" || t === "copy" || t === "rotate" || t === "mirror";
/** Uneltele care prind puncte (cu marcaj și etichetă) */
export const snapTool = (t: Tool) => chainTool(t) || xfTool(t) || t === "node" || t === "surface" || t === "load" || t === "post" || t === "brace" || t === "roof" || t === "fill" || t === "stretch" || t === "extend" || t === "trim" || t === "measure" || t === "deck";

export const SECTION_COLORS = [0xc8a06a, 0x9c6b3a, 0xd8b98a, 0x7d8f69, 0xb3824f, 0x8a6d9e, 0x6f8fa8, 0xc77f5d];
export const UTIL_COLOR = (u: number | null | undefined) => (u == null ? 0xc4c9cf : ({ ok: 0x7cc495, warn: 0xf0c05a, bad: 0xe0706a })[utilClass(u)]);
export const v3 = (p: V3) => new THREE.Vector3(p[0], p[1], p[2]);
export const SNAP_COLOR = { node: 0x2f7fe0, grid: 0x3f7fc8, mid: 0xd08a1e, onbar: 0xc0392b, free: 0x6b7684, perp: 0x8e44ad, par: 0x16a085, ext: 0x16a085, wall: 0xb8860b, bgend: 0xc2410c, bgint: 0xc2410c, bgmid: 0xc2410c, bgline: 0xc2410c } as const;
export const SNAP_LABEL = { node: "nod", grid: "grilă", mid: "mijlocul barei", onbar: "pe bară", free: "punct liber", perp: "perpendicular", par: "paralel cu", ext: "prelungirea", wall: "axa peretelui", bgend: "capăt de linie din fundal", bgint: "intersecție din fundal", bgmid: "mijloc de linie din fundal", bgline: "pe linia din fundal" } as const;

/** Numele axei k: X = 1, 2, 3…, Y = A, B, C… */
export const axisName = (dir: "x" | "y", k: number) => (dir === "x" ? String(k + 1) : k < 26 ? String.fromCharCode(65 + k) : `A${k - 25}`);

export const isSel = (selection: Pick[], kind: Pick["kind"], i: number) => selection.some((s) => s.kind === kind && s.index === i);
/** Piesa aleasă a peretelui deschis ("" = niciuna); undefined = perete închis */
export const openedPart = (selection: Pick[], i: number) => selection.find((s) => s.kind === "wall" && s.index === i)?.part;
/** La secțiune: fața tăiată a unei piese se colorează doar dacă ea (sau tot peretele) e aleasă */
export const isPicked = (selection: Pick[], p: Pick) => isSel(selection, p.kind, p.index) && (!p.part || !openedPart(selection, p.index) || openedPart(selection, p.index) === p.part);
