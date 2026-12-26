// Verificările panoului Vierendeel, pe grupuri pentru panoul de verificări.
import { fmtNum, type CheckResult, type PanelResult, type WallMemberResult } from "../types";

const member = (m: WallMemberResult) =>
  `${m.name} · ${m.combination}${m.x ? ` · x = ${fmtNum(m.x)} m` : ""} · N = ${fmtNum(m.forces.n)} kN, M = ${fmtNum(m.forces.m_y)} kNm`;

export function panelGroups(p: PanelResult): { title: string; checks: CheckResult[]; util: number; key: string }[] {
  const out = [
    { key: "top", title: member(p.top_chord), checks: p.top_chord.report.checks, util: p.top_chord.max_utilization },
    { key: "bottom", title: member(p.bottom_chord), checks: p.bottom_chord.report.checks, util: p.bottom_chord.max_utilization },
    { key: "post", title: member(p.post), checks: p.post.report.checks, util: p.post.max_utilization },
  ];
  if (p.joint) {
    const j = p.joint.report;
    const gc = j.governing !== null ? j.cases[j.governing] : null;
    out.push({ key: "joint", title: `${p.joint.name}${gc ? ` · ${gc.name}` : ""}`, checks: [...j.geometry, ...(gc?.checks ?? [])], util: j.max_utilization });
  }
  if (p.screws) {
    const sc = p.screws;
    out.push({ key: "joint", title: `Nodul traversă–talpă (șuruburi axiale) · ${sc.combination} · M = ${fmtNum(sc.m)} kNm`, checks: sc.checks, util: sc.max_utilization });
  }
  return out;
}

/** Rezumatul modelului, pe un rând. */
export function panelSummary(p: PanelResult): string {
  const m = p.model;
  return `d = ${fmtNum(m.depth, 0)} mm · EI_ef = ${fmtNum(m.ei_eff, 0)} kNm² (fețe separate ${fmtNum(m.ei_separate, 0)}, compus ${fmtNum(m.ei_full, 0)}) · η = ${fmtNum(m.eta, 2)} · k_r = ${m.k_r === null ? "articulat" : `${fmtNum(m.k_r, 2)} kNm/rad`}${m.straw_weight > 0 ? ` · paie ${fmtNum(m.straw_weight, 3)} kN/m` : ""}`;
}
