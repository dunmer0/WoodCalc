// Chertarea (prag): tipurile, calculul (woodcalc-core::notch) și o chertare nouă.
import { invoke } from "@tauri-apps/api/core";
import { newJoint, type JointState } from "./project.svelte";
import type { Action, CheckResult, LoadDuration, ServiceClass } from "./types";

export type StepKind = "front" | "heel";
export interface StepJointSpec {
  kind: StepKind;
  strut: string;
  chord: string;
  b: number;
  chord_h: number;
  alpha_deg: number;
  t_v: number;
  l_v: number;
  service_class: ServiceClass;
  /** Înălțimea piesei comprimate [mm], doar pentru schiță */
  strut_h?: number;
}
export interface StepCase { name: string; duration: LoadDuration; n: number }
export interface StepCaseResult { name: string; n: number; checks: CheckResult[]; max_utilization: number }
export interface StepReport { geometry: CheckResult[]; cases: StepCaseResult[]; governing: number | null; max_utilization: number }
export interface NotchState {
  spec: StepJointSpec;
  /** Compresiunea caracteristică pe acțiuni [kN] */
  forces: number[];
  direct: StepCase[];
  /** Acțiunile modelului din care vine (altfel cele ale proiectului) */
  actions?: Action[];
  /** Numele pieselor (din model) */
  names?: [string, string];
  notes?: string[];
}

export const analyzeNotch = (n: NotchState, actions: Action[]) =>
  invoke<StepReport>("analyze_notch", {
    input: { spec: n.spec, actions: actions.map((a) => ({ ...a, exclusive_group: a.exclusive_group || null })), forces: n.forces, direct: n.direct },
  });

export function newNotch(name: string): JointState {
  const j = newJoint(name);
  j.notch = {
    spec: { kind: "front", strut: "C24", chord: "C24", b: 100, chord_h: 200, alpha_deg: 45, t_v: 40, l_v: 300, service_class: "SC2" },
    forces: [],
    direct: [{ name: "Ipoteza 1", duration: "short_term", n: 20 }],
    names: ["Contrafișa", "Grinda"],
  };
  j.mode = "direct";
  return j;
}
