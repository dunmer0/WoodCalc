// Grupuri repetate: același cadru copiat de mai multe ori. Modifici o copie (bare, secțiuni,
// articulații, reazeme, încărcări pe bare) și modificarea trece în toate celelalte.
import type { Affine, RepGroup, SBar, StructureSpec, V3 } from "./structure3d";
import { addBar, connectAll, mergeNodes, nodeAt, nodeV, removeBars, removeNode, round } from "./structure3d";

export const IDENT: Affine = [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]];
export const apply = (m: Affine, p: V3): V3 => [0, 1, 2].map((r) => m[r][0] * p[0] + m[r][1] * p[1] + m[r][2] * p[2] + m[r][3]) as V3;
/** Matricea unei funcții afine oarecare (mutare, rotire, oglindire) */
export function affineOf(f: (p: V3) => V3): Affine {
  const o = f([0, 0, 0]), ex = f([1, 0, 0]), ey = f([0, 1, 0]), ez = f([0, 0, 1]);
  return [0, 1, 2].map((r) => [ex[r] - o[r], ey[r] - o[r], ez[r] - o[r], o[r]]) as Affine;
}
export function mul(a: Affine, b: Affine): Affine {
  return [0, 1, 2].map((r) => [0, 1, 2, 3].map((c) => a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c] + (c === 3 ? a[r][3] : 0))) as Affine;
}
export function inv(m: Affine): Affine {
  const [[a, b, c], [d, e, f], [g, h, i]] = m;
  const A = e * i - f * h, B = -(d * i - f * g), C = d * h - e * g;
  const det = a * A + b * B + c * C;
  const r = [
    [A, -(b * i - c * h), b * f - c * e],
    [B, a * i - c * g, -(a * f - c * d)],
    [C, -(a * h - b * g), a * e - b * d],
  ].map((row) => row.map((x) => x / det));
  const t = [0, 1, 2].map((k) => -(r[k][0] * m[0][3] + r[k][1] * m[1][3] + r[k][2] * m[2][3]));
  return r.map((row, k) => [row[0], row[1], row[2], t[k]]) as Affine;
}

const groupOf = (s: StructureSpec, id: string) => s.groups?.find((g) => g.id === id);
export const instBars = (s: StructureSpec, id: string, inst: number) => s.bars.map((b, k) => (b.grp === id && b.inst === inst ? k : -1)).filter((k) => k >= 0);

/** Semnătura copiei: barele, reazemele capetelor și încărcările pe bare, în sistemul originalului. */
export function signature(s: StructureSpec, g: RepGroup, inst: number): string {
  const m = g.m[inst];
  if (!m) return "";
  const mi = inv(m);
  const key = (n: number) => apply(mi, nodeV(s.nodes[n])).map((x) => round(x, 3).toFixed(3)).join(",");
  const items: string[] = [];
  const nodes = new Set<number>();
  for (const k of instBars(s, g.id, inst)) {
    const b = s.bars[k];
    let ki = key(b.i), kj = key(b.j), hi = b.hinge_i, hj = b.hinge_j;
    if (ki > kj) { [ki, kj] = [kj, ki]; [hi, hj] = [hj, hi]; }
    nodes.add(b.i); nodes.add(b.j);
    const loads = s.bar_loads.filter((l) => l.bar === k && !l.auto).map((l) => `${l.action}:${l.q1}:${l.q2}:${l.a}:${l.b}:${l.dir}:${l.projected}`).sort().join("|");
    items.push(`${ki};${kj};${b.section};${hi};${hj};${b.roll_deg};${!!b.tension_only};${b.compression_only ? "c;" : ""}${b.beta_y};${b.beta_z};${b.ltb_braced};${b.restraint_z != null ? `s${b.restraint_z};` : ""}${JSON.stringify(b.ecc ?? null)};${loads}`);
  }
  for (const n of nodes) {
    const sp = s.supports.find((x) => x.node === n);
    if (sp) items.push(`S${key(n)};${+sp.ux}${+sp.uy}${+sp.uz}${+sp.rx}${+sp.ry}${+sp.rz}${(sp.k ?? []).some((x) => x != null) ? `;${sp.k!.join(",")}` : ""}${sp.compression_only ? ";c" : ""}`);
  }
  return items.sort().join("\n");
}

const nextId = (s: StructureSpec) => {
  let k = 1;
  while (s.groups?.some((g) => g.id === `g${k}`)) k++;
  return `g${k}`;
};

/**
 * Copiază barele `src` de `count` ori cu transformarea f (copia c = f aplicată de c ori) și le face
 * grup repetat. Dacă `src` e exact o copie a unui grup existent, copiile noi intră în acel grup.
 * Întoarce barele noi sau un mesaj de eroare.
 */
export function copyAsGroup(s: StructureSpec, src: SBar[], f: (p: V3) => V3, count: number): SBar[] | string {
  if (!src.length) return "Selectează barele cadrului.";
  const tagged = [...new Set(src.map((b) => b.grp ?? ""))];
  let g: RepGroup | undefined;
  let base: Affine = IDENT;
  if (tagged.length === 1 && tagged[0]) {
    g = groupOf(s, tagged[0]);
    const inst = src[0].inst!;
    const all = instBars(s, tagged[0], inst).map((k) => s.bars[k]);
    if (!g || !g.m[inst] || src.some((b) => b.inst !== inst) || all.some((b) => !src.includes(b)))
      return "Selecția conține doar o parte dintr-un grup repetat: selectează o copie întreagă (sau desfă grupul).";
    base = g.m[inst]!;
  } else if (tagged.some(Boolean)) {
    return "Selecția amestecă bare din grupuri repetate cu bare obișnuite.";
  } else {
    if (!s.groups) s.groups = [];
    g = { id: nextId(s), name: `Grup ${s.groups.length + 1}`, m: [IDENT], sig: [""] };
    s.groups.push(g);
    for (const b of src) { b.grp = g.id; b.inst = 0; }
  }
  const F = affineOf(f);
  const srcData = src.map((b) => ({ bar: b, pi: nodeV(s.nodes[b.i]), pj: nodeV(s.nodes[b.j]), si: s.supports.find((x) => x.node === b.i), sj: s.supports.find((x) => x.node === b.j) }));
  const made: SBar[] = [];
  let Fc = IDENT;
  for (let c = 1; c <= Math.max(1, count); c++) {
    Fc = mul(F, Fc);
    const inst = g.m.length;
    g.m.push(mul(Fc, base));
    g.sig.push("");
    for (const d of srcData) {
      const i = nodeAt(s, apply(Fc, d.pi)), j = nodeAt(s, apply(Fc, d.pj));
      const nb: SBar = { ...JSON.parse(JSON.stringify(d.bar)), name: d.bar.name ? `${d.bar.name.replace(/ \(c\d+\)$/, "")} (c${inst})` : "", i, j, grp: g.id, inst };
      const n0 = s.bars.length;
      const k = addBar(s, nb);
      if (k < n0) continue;
      made.push(s.bars[k]); // obiectul din model (poate fi proxy-ul reactiv)
      for (const [n, sp] of [[i, d.si], [j, d.sj]] as const) if (sp && !s.supports.some((x) => x.node === n)) s.supports.push({ ...sp, node: n });
    }
  }
  mergeNodes(s);
  connectAll(s);
  g.sig = g.m.map((_, k) => signature(s, g!, k));
  return made.filter((b) => s.bars.includes(b));
}

/** Barele netagate care stau cu ambele capete pe aceeași copie devin parte din ea (bară nouă desenată în cadru). */
function adopt(s: StructureSpec, g: RepGroup) {
  const nodeInst = new Map<number, Set<number>>();
  s.bars.forEach((b) => {
    if (b.grp !== g.id) return;
    for (const n of [b.i, b.j]) {
      if (!nodeInst.has(n)) nodeInst.set(n, new Set());
      nodeInst.get(n)!.add(b.inst!);
    }
  });
  for (const b of s.bars) {
    if (b.grp) continue;
    const a = nodeInst.get(b.i), c = nodeInst.get(b.j);
    if (!a || !c) continue;
    const both = [...a].filter((x) => c.has(x));
    if (both.length === 1 && a.size === 1 && c.size === 1) { b.grp = g.id; b.inst = both[0]; }
  }
}

/** Copiază copia `from` peste toate celelalte copii ale grupului. */
export function propagate(s: StructureSpec, g: RepGroup, from: number) {
  const ms = g.m[from]!;
  const msi = inv(ms);
  const srcK = instBars(s, g.id, from);
  const src = srcK.map((k) => ({
    bar: JSON.parse(JSON.stringify(s.bars[k])) as SBar,
    pi: apply(msi, nodeV(s.nodes[s.bars[k].i])),
    pj: apply(msi, nodeV(s.nodes[s.bars[k].j])),
    si: s.supports.find((x) => x.node === s.bars[k].i),
    sj: s.supports.find((x) => x.node === s.bars[k].j),
    loads: s.bar_loads.filter((l) => l.bar === k && !l.auto).map((l) => ({ ...l })),
  }));
  // scoate barele celorlalte copii și nodurile rămase fără bare
  const dead = new Set(s.bars.map((b, k) => (b.grp === g.id && b.inst !== from ? k : -1)).filter((k) => k >= 0));
  const ends = new Set<number>();
  for (const k of dead) { ends.add(s.bars[k].i); ends.add(s.bars[k].j); }
  removeBars(s, dead);
  const used = new Set<number>();
  for (const b of s.bars) { used.add(b.i); used.add(b.j); }
  for (const f of s.surfaces) for (const n of f.nodes) used.add(n);
  for (const n of [...ends].sort((a, b) => b - a)) if (!used.has(n)) removeNode(s, n);
  // pune la loc copiile
  g.m.forEach((m, inst) => {
    if (!m || inst === from) return;
    for (const c of src) {
      const i = nodeAt(s, apply(m, c.pi)), j = nodeAt(s, apply(m, c.pj));
      const k = addBar(s, { ...JSON.parse(JSON.stringify(c.bar)), name: c.bar.name ? `${c.bar.name.replace(/ \(c\d+\)$/, "")} (c${inst})` : "", i, j, grp: g.id, inst });
      if (k < 0) continue;
      for (const l of c.loads) s.bar_loads.push({ ...l, bar: k });
      for (const [n, sp] of [[i, c.si], [j, c.sj]] as const) {
        s.supports = s.supports.filter((x) => x.node !== n);
        if (sp) s.supports.push({ ...sp, node: n });
      }
    }
  });
  mergeNodes(s);
  connectAll(s);
  g.sig = g.m.map((_, k) => signature(s, g, k));
}

/**
 * După orice modificare: dacă s-a schimbat o singură copie a unui grup, ea se copiază peste
 * celelalte. Întoarce un mesaj (sau "").
 */
export function syncGroups(s: StructureSpec): string {
  if (!s.groups?.length) return "";
  const msgs: string[] = [];
  for (const g of [...s.groups]) {
    adopt(s, g);
    // copiile rămase fără bare ies din grup
    g.m.forEach((m, k) => { if (m && !instBars(s, g.id, k).length) g.m[k] = null; });
    if (g.m.filter(Boolean).length < 2) { ungroup(s, g.id); continue; }
    const now = g.m.map((_, k) => signature(s, g, k));
    const changed = now.map((x, k) => (g.m[k] && x !== g.sig[k] ? k : -1)).filter((k) => k >= 0);
    if (changed.length === 1) {
      propagate(s, g, changed[0]);
      msgs.push(`${g.name}: modificarea s-a copiat în ${g.m.filter(Boolean).length - 1} copii.`);
    } else if (changed.length > 1) {
      g.sig = now;
      msgs.push(`${g.name}: s-au schimbat mai multe copii deodată, nu s-a copiat nimic.`);
    }
  }
  return msgs.join(" ");
}

/** Mutarea / rotirea unor copii întregi: transformările lor se actualizează (nu e o modificare). */
export function moveInstances(s: StructureSpec, movedBars: SBar[], f: Affine) {
  for (const g of s.groups ?? []) {
    g.m.forEach((m, k) => {
      if (!m) return;
      const bs = s.bars.filter((b) => b.grp === g.id && b.inst === k);
      if (bs.length && bs.every((b) => movedBars.includes(b))) g.m[k] = mul(f, m);
    });
  }
}
/** Recalculează semnăturile (după mutarea copiilor întregi). */
export function resign(s: StructureSpec) {
  for (const g of s.groups ?? []) g.sig = g.m.map((_, k) => signature(s, g, k));
}

export function ungroup(s: StructureSpec, id: string) {
  for (const b of s.bars) if (b.grp === id) { delete b.grp; delete b.inst; }
  s.groups = (s.groups ?? []).filter((g) => g.id !== id);
}
/** Scoate copia `inst` din grup (rămâne ca bare obișnuite). */
export function detach(s: StructureSpec, id: string, inst: number) {
  const g = groupOf(s, id);
  if (!g) return;
  for (const b of s.bars) if (b.grp === id && b.inst === inst) { delete b.grp; delete b.inst; }
  g.m[inst] = null;
  if (g.m.filter(Boolean).length < 2) ungroup(s, id);
}
