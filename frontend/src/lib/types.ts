// Oglindesc tipurile serde din crate-urile Rust.

export type ServiceClass = "SC1" | "SC2" | "SC3";
export type LoadDuration = "permanent" | "long_term" | "medium_term" | "short_term" | "instantaneous";
export type MaterialKind = "solid" | "glulam";
export type ActionKind =
  | "permanent"
  | "imposed_residential"
  | "imposed_office"
  | "imposed_assembly"
  | "imposed_shopping"
  | "imposed_storage"
  | "roof"
  | "snow"
  | "wind"
  | "temperature";

export interface MaterialProps {
  f_m_k: number; f_t0_k: number; f_t90_k: number; f_c0_k: number; f_c90_k: number; f_v_k: number;
  e0_mean: number; e0_05: number; g_mean: number; g_05: number; rho_k: number; rho_mean: number;
}
export interface MaterialEntry { id: string; name: string; kind: MaterialKind; props: MaterialProps }

export interface DesignForces { n: number; m_y: number; m_z: number; v_z: number; v_y: number }
export interface Stability { l_ef_y: number | null; l_ef_z: number | null; l_ef_ltb: number | null }
export interface Bearing { force: number; length: number; extension: number; k_c90: number }
export interface MemberDesign {
  material: string;
  section: { b: number; h: number };
  service_class: ServiceClass;
  k_sys: number;
  stability: Stability;
  bearing: Bearing | null;
}

export interface Value { symbol: string; value: number; unit: string }
export interface CheckResult { reference: string; title: string; utilization: number; values: Value[] }
export interface DesignStrengths {
  k_mod: number; gamma_m: number; f_m_y_d: number; f_m_z_d: number; f_t0_d: number;
  f_c0_d: number; f_c90_d: number; f_v_d: number;
}
export interface MemberReport {
  duration: LoadDuration; strengths: DesignStrengths; checks: CheckResult[];
  max_utilization: number; ok: boolean;
}

export interface Action { name: string; kind: ActionKind; duration: LoadDuration | null; exclusive_group: string | null }
export interface Combination { name: string; kind: string; factors: number[]; leading: number | null; duration: LoadDuration }
export interface CombinationResult { combination: Combination; forces: DesignForces; report: MemberReport }
export interface ElementReport { results: CombinationResult[]; governing: number | null }

export const DURATIONS: { id: LoadDuration; label: string }[] = [
  { id: "permanent", label: "Permanentă" },
  { id: "long_term", label: "Lungă durată" },
  { id: "medium_term", label: "Durată medie" },
  { id: "short_term", label: "Scurtă durată" },
  { id: "instantaneous", label: "Instantanee" },
];

export const ACTION_KINDS: { id: ActionKind; label: string }[] = [
  { id: "permanent", label: "Permanentă (G)" },
  { id: "imposed_residential", label: "Utilă – rezidențial" },
  { id: "imposed_office", label: "Utilă – birouri" },
  { id: "imposed_assembly", label: "Utilă – întruniri" },
  { id: "imposed_shopping", label: "Utilă – comercial" },
  { id: "imposed_storage", label: "Utilă – depozitare" },
  { id: "roof", label: "Utilă pe acoperiș" },
  { id: "snow", label: "Zăpadă" },
  { id: "wind", label: "Vânt" },
  { id: "temperature", label: "Temperatură" },
];

export const durationLabel = (d: LoadDuration) => DURATIONS.find((x) => x.id === d)?.label ?? d;
