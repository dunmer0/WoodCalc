// Modelul de export (oglinda crate-urilor wc-takeoff, wc-drawing, wc-ifc) și apelurile spre Rust.
import { invoke } from "../invoke";
import type { V3 } from "../structure/structure3d";

export interface CutPlane { n: V3; q: V3 }
/** Piesă de lemn: `o` = centrul secțiunii la început, axele x (lung), y (b), z (h); m, secțiunea în mm */
export interface Part {
  name: string; group: string; material: string; b: number; h: number; length: number; angles: string;
  o: V3; x: V3; y: V3; z: V3; cuts: CutPlane[];
  /** Găurile care se dau înainte de montaj: x de la începutul piesei, y și z de la axă [mm] */
  holes?: { x: number; y: number; z: number; axis: "y" | "z"; d: number }[];
  /** Crestăturile: conturul scos, în planul x–z al piesei [mm] */
  notches?: { outline: [number, number][]; note: string }[];
  /** Barele structurii 3D din care e făcută piesa (doar în interfață) */
  bars?: number[];
}
export interface PanelArea { name: string; area: number }
export type HardwareKind = "connector" | "plate" | "fastener" | "anchor";
export interface Hardware { kind: HardwareKind; name: string; count: number; mass?: number | null; place?: string }
export type SourceKind = "structure" | "roof" | "truss" | "wall" | "floor" | "beam" | "joint";
export interface Source {
  id: string; name: string; kind: SourceKind; count: number; storey: string; elevation: number;
  parts: Part[]; panels: PanelArea[]; hardware: Hardware[]; notes: string[];
}
export interface Info { project: string; number: string; beneficiary: string; location: string; phase: string; company: string; address: string; registration: string; contact: string; engineer: string; checker: string; date: string }
export interface ExportModel { info: Info; sources: Source[]; waste: number }

export interface WoodRow { mark: string; group: string; material: string; b: number; h: number; count: number; length: number; angles: string; volume: number; places: string[] }
export interface Takeoff {
  wood: WoodRow[];
  sections: { material: string; b: number; h: number; count: number; length: number; volume: number; mass: number }[];
  panels: { name: string; area: number; places: string[] }[];
  hardware: { kind: HardwareKind; name: string; count: number; mass: number | null; places: string[] }[];
  volume: number; volume_order: number; mass: number; notes: string[];
}

export type P2 = [number, number];
export type Layer = "lemn" | "metal" | "cote" | "marci" | "texte" | "cartus" | "axe" | "ascuns" | "hasura" | "pozitii";
export type Entity =
  | { t: "line"; a: P2; b: P2; l: Layer }
  | { t: "circle"; c: P2; r: number; l: Layer }
  | { t: "text"; p: P2; h: number; s: string; anchor: number; angle: number; l: Layer }
  | { t: "logo"; p: P2; w: number; h: number; l: Layer };
export interface ViewSpec { title: string; sources: string[]; u: V3; v: V3; cut?: number | null; dims?: boolean }
export interface SheetGroup { title: string; views: ViewSpec[]; table: boolean; pieces?: boolean }
export type Paper = "A4" | "A3" | "A2" | "A1";
export interface SheetsRequest { model: ExportModel; groups: SheetGroup[]; paper: Paper; scale: number | null; details: Detail[]; title_block: TitleBlock | null; logo: Bitmap | null }
/** Celulă din cartuș: titlul mic și conținutul, text liber cu câmpuri („{nr} / {total}”) */
export interface TitleCell { label: string; value: string; width: number; size: number }
export interface TitleRow { height: number; cells: TitleCell[] }
/** Cartușul și marginile planșei [mm]; `reach` = de la stânga lui la marginea foii, `logo` = lățimea coloanei cu sigla, 0 = fără */
export interface TitleBlock { reach: number; logo: number; rows: TitleRow[]; left: number; edge: number }
export interface TitlePreview { block: TitleBlock; sheet: Sheet; cells: { row: number; cell: number; p: P2; w: number; h: number }[]; presets: [string, TitleBlock][]; fields: [string, string][] }
/** Sigla pentru DXF: culorile AutoCAD ale pixelilor, 0 = transparent */
export interface Bitmap { w: number; h: number; px: number[] }
export interface Sheet { title: string; number: number; w: number; h: number; scale: number; details: boolean; entities: Entity[] }
/** Detaliu în mm pe hârtie, la scara 1:`real` */
export interface Detail { title: string; w: number; h: number; real: number; entities: Entity[] }
export type IfcSchema = "IFC4" | "IFC2X3";

export const exportTakeoff = (model: ExportModel) => invoke<Takeoff>("export_takeoff", { model });
export const exportXlsx = (model: ExportModel) => invoke<number[]>("export_xlsx", { model });
export const exportSheets = (request: SheetsRequest) => invoke<Sheet[]>("export_sheets", { request });
export const exportDxf = (request: SheetsRequest) => invoke<string>("export_dxf", { request });
export const titlePreview = (block: TitleBlock | null, info: Info, paper: Paper, logo: boolean) => invoke<TitlePreview>("title_block_preview", { block, info, paper, logo });
export const exportIfc = (model: ExportModel, schema: IfcSchema) => {
  const now = new Date();
  return invoke<string>("export_ifc", { model, schema, stamp: now.toISOString().slice(0, 19), epoch: Math.floor(now.getTime() / 1000) });
};

/** Opțiunile exportului, păstrate cu proiectul */
export interface ExportOptions {
  /** Bucăți identice pe sursă (0 = nu intră); lipsă = valoarea propusă */
  counts: Record<string, number>;
  waste: number; paper: Paper; scale: number | null; schema: IfcSchema;
  table: boolean; details: boolean; axo: boolean;
  /** Desenul de execuție al fiecărei piese (lipsă = da) */
  pieces?: boolean;
}
export const defaultExportOptions = (): ExportOptions => ({ counts: {}, waste: 10, paper: "A3", scale: null, schema: "IFC4", table: true, details: true, axo: true, pieces: true });
