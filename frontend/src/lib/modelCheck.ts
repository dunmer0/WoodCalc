// Verificarea modelului 3D înainte de calcul: noduri nelegate, bare suprapuse sau nule, capete
// libere, noduri foarte apropiate, încrucișări aproape atinse, reazeme lipsă, mecanisme raportate de
// calcul. Fiecare problemă arată spre nodul sau bara ei și unele au o reparare automată.
import { add, connectAll, dot, mergeNodes, nodeV, norm, removeBars, removeNode, round, scale, sub, type StructureSpec, type V3 } from "./structure3d";

import { onWall } from "./structureShell";

export type IssueLevel = "error" | "warn" | "info";
export interface ModelIssue {
  level: IssueLevel;
  text: string;
  nodes: number[];
  bars: number[];
  /** Punctul spre care se duce vederea */
  at: V3 | null;
  /** Repararea automată (dacă există) */
  fix?: { label: string; run: (s: StructureSpec) => void };
}

const TOL = 1e-3;

/** Distanța minimă dintre segmentele p0–p1 și q0–q1 și parametrii punctelor */
function segDist(p0: V3, p1: V3, q0: V3, q1: V3) {
  const d1 = sub(p1, p0), d2 = sub(q1, q0), r = sub(p0, q0);
  const a = dot(d1, d1), e = dot(d2, d2), f = dot(d2, r);
  let s = 0, t = 0;
  const c = dot(d1, r), b = dot(d1, d2), den = a * e - b * b;
  s = den > 1e-12 ? Math.min(1, Math.max(0, (b * f - c * e) / den)) : 0;
  t = (b * s + f) / e;
  if (t < 0) { t = 0; s = Math.min(1, Math.max(0, -c / a)); } else if (t > 1) { t = 1; s = Math.min(1, Math.max(0, (b - c) / a)); }
  const pc = add(p0, scale(d1, s)), qc = add(q0, scale(d2, t));
  return { d: norm(sub(pc, qc)), s, t, pc, qc };
}

/**
 * Problemele modelului. `mechanism` = mesajul de mecanism al calculului (dacă a dat unul), din care
 * se scoate nodul sau bara pomenită.
 */
export function checkModel(s: StructureSpec, mechanism: string | null = null): ModelIssue[] {
  const out: ModelIssue[] = [];
  const P = s.nodes.map(nodeV);
  const deg = s.nodes.map(() => 0);
  s.bars.forEach((b) => { deg[b.i]++; deg[b.j]++; });
  const inSurface = new Set(s.surfaces.flatMap((f) => f.nodes));
  const sup = new Set(s.supports.map((x) => x.node));
  // nodurile de pe talpa unui perete reazemă pe el
  for (const w of s.walls ?? []) P.forEach((q, n) => { if (onWall(w, q) !== null) sup.add(n); });
  const name = (k: number) => s.bars[k].name || `Bara ${k + 1}`;

  if (!s.bars.length) return out;
  if (!sup.size) out.push({ level: "error", text: "Modelul nu are niciun reazem.", nodes: [], bars: [], at: null });

  if (mechanism) {
    const mn = /nodul (\d+)/.exec(mechanism), mb = /bara (\d+)/.exec(mechanism);
    const n = mn ? Number(mn[1]) - 1 : null, k = mb ? Number(mb[1]) - 1 : null;
    out.push({
      level: "error",
      text: `Zonă instabilă: ${mechanism.replace(/^structura e mecanism: /, "")}.`,
      nodes: n !== null && P[n] ? [n] : [],
      bars: k !== null && s.bars[k] ? [k] : [],
      at: n !== null && P[n] ? P[n] : k !== null && s.bars[k] ? scale(add(P[s.bars[k].i], P[s.bars[k].j]), 0.5) : null,
    });
  }

  // bare nule
  s.bars.forEach((b, k) => {
    if (norm(sub(P[b.j], P[b.i])) < TOL) out.push({ level: "error", text: `${name(k)} are lungimea zero.`, nodes: [b.i], bars: [k], at: P[b.i], fix: { label: "Șterge bara", run: (m) => removeBars(m, new Set([k])) } });
  });

  // bare suprapuse (coliniare, cu o porțiune comună)
  for (let a = 0; a < s.bars.length; a++) {
    const A = s.bars[a], pa = P[A.i], da = sub(P[A.j], pa), La = norm(da);
    if (La < TOL) continue;
    for (let c = a + 1; c < s.bars.length; c++) {
      const C = s.bars[c], dc = sub(P[C.j], P[C.i]), Lc = norm(dc);
      if (Lc < TOL || Math.abs(dot(da, dc)) / (La * Lc) < 0.9999) continue;
      // pe aceeași dreaptă?
      const off = (p: V3) => { const t = dot(sub(p, pa), da) / (La * La); return norm(sub(p, add(pa, scale(da, t)))); };
      if (off(P[C.i]) > TOL || off(P[C.j]) > TOL) continue;
      const t1 = dot(sub(P[C.i], pa), da) / (La * La), t2 = dot(sub(P[C.j], pa), da) / (La * La);
      const lo = Math.max(0, Math.min(t1, t2)), hi = Math.min(1, Math.max(t1, t2));
      if ((hi - lo) * La > 0.01) {
        out.push({ level: "error", text: `${name(a)} și ${name(c)} se suprapun pe ${round((hi - lo) * La, 2)} m.`, nodes: [], bars: [a, c], at: add(pa, scale(da, (lo + hi) / 2)), fix: { label: `Șterge ${name(c)}`, run: (m) => removeBars(m, new Set([c])) } });
      }
    }
  }

  // noduri fără bare
  s.nodes.forEach((_, n) => {
    if (deg[n] === 0 && !inSurface.has(n)) out.push({ level: "warn", text: `Nodul ${n + 1} nu are nicio bară.`, nodes: [n], bars: [], at: P[n], fix: { label: "Șterge nodul", run: (m) => removeNode(m, n) } });
  });

  // noduri foarte apropiate (1 mm … 5 cm), nelegate
  for (let a = 0; a < P.length; a++) for (let b = a + 1; b < P.length; b++) {
    const d = norm(sub(P[a], P[b]));
    if (d >= TOL && d < 0.05) out.push({ level: "warn", text: `Nodurile ${a + 1} și ${b + 1} sunt la ${round(d * 1000, 0)} mm unul de altul, dar nu sunt legate.`, nodes: [a, b], bars: [], at: P[a], fix: { label: "Unește-le", run: (m) => { m.nodes[b] = { ...m.nodes[a] }; mergeNodes(m); } } });
  }

  // un nod pe o bară fără ca bara să fie împărțită acolo; încrucișări nelegate sau aproape atinse
  let unlinked = 0;
  s.bars.forEach((B, k) => {
    const pi = P[B.i], d = sub(P[B.j], pi), L2 = dot(d, d);
    if (L2 < 1e-9) return;
    P.forEach((q, n) => {
      if (n === B.i || n === B.j) return;
      const t = dot(sub(q, pi), d) / L2;
      if (t <= 1e-6 || t >= 1 - 1e-6) return;
      const e = norm(sub(add(pi, scale(d, t)), q));
      if (e < TOL) unlinked++;
      else if (e < 0.02 && deg[n] === 1 && !sup.has(n)) out.push({ level: "warn", text: `Capătul din nodul ${n + 1} trece la ${round(e * 1000, 0)} mm pe lângă ${name(k)}, fără să se lege de ea.`, nodes: [n], bars: [k], at: q, fix: { label: "Leagă de bară", run: (m) => { const p2 = nodeV(m.nodes[B.i]), d2 = sub(nodeV(m.nodes[B.j]), p2); const f = add(p2, scale(d2, t)); m.nodes[n] = { x: round(f[0]), y: round(f[1]), z: round(f[2]) }; connectAll(m); } } });
    });
  });
  for (let a = 0; a < s.bars.length; a++) for (let c = a + 1; c < s.bars.length; c++) {
    const A = s.bars[a], C = s.bars[c];
    if (A.i === C.i || A.i === C.j || A.j === C.i || A.j === C.j) continue;
    const r = segDist(P[A.i], P[A.j], P[C.i], P[C.j]);
    if (r.s <= 1e-6 || r.s >= 1 - 1e-6 || r.t <= 1e-6 || r.t >= 1 - 1e-6) continue;
    if (r.d < TOL) unlinked++;
  }
  if (unlinked) out.push({ level: "error", text: `${unlinked} noduri sau încrucișări stau pe bare care nu sunt împărțite acolo (barele nu sunt legate).`, nodes: [], bars: [], at: null, fix: { label: "Leagă barele la intersecții", run: (m) => connectAll(m) } });

  // capete libere: nod cu o singură bară, fără reazem (consolă); doar informativ
  const free = s.nodes.map((_, n) => n).filter((n) => deg[n] === 1 && !sup.has(n));
  for (const n of free.slice(0, 30)) {
    const k = s.bars.findIndex((b) => b.i === n || b.j === n);
    out.push({ level: "info", text: `Capăt liber în nodul ${n + 1} (${name(k)} e în consolă acolo).`, nodes: [n], bars: [k], at: P[n] });
  }
  if (free.length > 30) out.push({ level: "info", text: `Încă ${free.length - 30} capete libere.`, nodes: [], bars: [], at: null });

  // bare cu secțiune lipsă
  s.bars.forEach((b, k) => { if (!s.sections[b.section]) out.push({ level: "error", text: `${name(k)} nu are secțiune.`, nodes: [], bars: [k], at: scale(add(P[b.i], P[b.j]), 0.5) }); });

  // suprafețe fără purtătoare
  s.surfaces.forEach((f, k) => {
    if (f.nodes.length < 3 || f.nodes.some((n) => !P[n])) out.push({ level: "error", text: `Suprafața „${f.name}” (${k + 1}) are mai puțin de 3 noduri.`, nodes: [], bars: [], at: null });
  });

  const rank = { error: 0, warn: 1, info: 2 };
  return out.sort((a, b) => rank[a.level] - rank[b.level]);
}
