// Rezultatele unui perete pe rânduri și verificările rândului ales: pagina peretelui și Model 3D.
import { fmtNum, type CheckResult, type WallAnalysis, type WallMemberResult } from "../types";

export type Row = { key: string; name: string; description: string; combo: string; util: number };
export function wallRows(analysis: WallAnalysis): Row[] {
  const out: Row[] = analysis.members.map((m, i) => ({ key: `m:${i}`, name: m.name, description: m.description, combo: m.combination, util: m.max_utilization }));
  analysis.bearings.forEach((b, i) => out.push({ key: `b:${i}`, name: b.name, description: `strivire ⊥ fibre, F = ${fmtNum(b.result.force_d)} kN`, combo: b.result.combination, util: b.result.max_utilization }));
  (analysis.vierendeels ?? []).forEach((vr, i) => out.push({ key: `v:${i}`, name: `Nodul montant–talpă · ${vr.name.replace("Buiandrug Vierendeel · ", "")}`, description: `M = ${fmtNum(vr.result.joint.m)} kNm, N = ${fmtNum(vr.result.joint.n)} kN, V = ${fmtNum(vr.result.joint.v)} kN${vr.result.k_r ? ` · k_r = ${fmtNum(vr.result.k_r, 0)} kNm/rad` : ""} · săgeată ${fmtNum(vr.result.deflection.reduce((a, x) => a + Math.max(x, 0), 0), 1)} mm`, combo: vr.result.joint.combination, util: vr.result.joint.max_utilization }));
  analysis.lintels.forEach((l, i) => out.push({ key: `l:${i}`, name: l.name, description: `L = ${fmtNum(l.span)} m, SLU + reazem + săgeată`, combo: l.uls.combination, util: l.max_utilization }));
  if (analysis.bracing) {
    const b = analysis.bracing;
    out.push({ key: "br", name: "Contravântuirea cu diagonale", description: `${b.active} diagonale active pe o direcție, L = ${fmtNum(b.length)} m la ${fmtNum(b.angle_deg, 0)}° · F_h,Ed = ${fmtNum(b.f_h_ed)} kN, în diagonală ${fmtNum(b.f_d_ed)} kN, la montanți ±${fmtNum(b.f_vert_ed)} kN`, combo: b.combination, util: b.max_utilization });
    if (b.diagonal) out.push({ key: "d", name: b.diagonal.name, description: b.diagonal.description, combo: b.diagonal.combination, util: b.diagonal.max_utilization });
  }
  if (analysis.racking) out.push({ key: "r", name: "Diafragma (șaiba) peretelui", description: `EC5 ${analysis.racking.method === "B" ? "9.2.4.3 metoda B" : "9.2.4.2 metoda A"} · F_v,Ed = ${fmtNum(analysis.racking.f_v_ed)} kN, F_v,Rd = ${fmtNum(analysis.racking.f_v_rd)} kN`, combo: analysis.racking.combination, util: analysis.racking.max_utilization });
  analysis.joints.forEach((j, i) => out.push({ key: `j:${i}`, name: j.name, description: j.description, combo: j.report.governing !== null ? j.report.cases[j.report.governing].name : "", util: j.report.max_utilization }));
  out.push({ key: "rules", name: "Reguli de alcătuire", description: "NP 005 5.3.1.2, EC5 9.2.4.2 / 10.8.2", combo: "", util: analysis.rules.reduce((a, c) => Math.max(a, c.utilization), 0) });
  return out;
}
export const worstRow = (rows: Row[]) => rows.reduce<Row | null>((a, r) => (!a || r.util > a.util ? r : a), null);

const member = (m: WallMemberResult) => `${m.name} · ${m.combination}${m.x ? ` · x = ${fmtNum(m.x)} m` : ""} · N = ${fmtNum(m.forces.n)} kN, M = ${fmtNum(m.forces.m_y)} kNm`;
export function wallGroups(analysis: WallAnalysis, key: string): { title: string; checks: CheckResult[] }[] {
  const [k, s] = key.split(":");
  const i = Number(s);
  if (k === "m") return [{ title: member(analysis.members[i]), checks: analysis.members[i].report.checks }];
  if (k === "v" && analysis.vierendeels?.[i]) return [{ title: `${analysis.vierendeels[i].name} · nodul · ${analysis.vierendeels[i].result.joint.combination}`, checks: analysis.vierendeels[i].result.joint.checks }];
  if (k === "b") return [{ title: `${analysis.bearings[i].name} · ${analysis.bearings[i].result.combination}`, checks: analysis.bearings[i].result.report.checks }];
  if (k === "l") {
    const l = analysis.lintels[i];
    return [
      { title: member(l.uls), checks: l.uls.report.checks },
      { title: `${l.bearing.name} · ${l.bearing.combination}`, checks: l.bearing.report.checks },
      { title: "SLS · săgeată", checks: l.sls.map((c) => ({ ...c, title: c.title.replace(/ \(predominantă: .*\)/, "") })) },
    ];
  }
  if ((k === "d" || k === "br") && analysis.bracing?.diagonal) return [{ title: member(analysis.bracing.diagonal), checks: analysis.bracing.diagonal.report.checks }];
  if (k === "br") return [];
  if (k === "r" && analysis.racking) return [{ title: `Diafragma · ${analysis.racking.combination}`, checks: analysis.racking.checks }];
  if (k === "j") {
    const r = analysis.joints[i].report;
    const g = r.governing !== null ? r.cases[r.governing] : null;
    return [{ title: `${analysis.joints[i].name} · alcătuire`, checks: r.geometry }, { title: `${analysis.joints[i].name} · SLU${g ? ` · ${g.name}` : ""}`, checks: g?.checks ?? [] }];
  }
  return [{ title: "Reguli de alcătuire", checks: analysis.rules }];
}
