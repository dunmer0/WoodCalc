<script lang="ts">
  // Schița cotată a unei îmbinări: vedere în planul îmbinării (tijele, a1…a4, unghiul, forțele)
  // și secțiune prin tijă (piesele, grosimile t1 / t2, planurile de forfecare).
  import { fmtNum, type JointSpec } from "../types";

  let { spec, label = "" }: { spec: JointSpec; label?: string } = $props();

  const W = 760, H = 320, EW = 520; // EW = lățimea vederii în plan
  const steel = $derived(spec.joint.kind.startsWith("steel"));
  const nail = $derived(spec.fastener.kind === "nail_smooth" || spec.fastener.kind === "nail_ring" || spec.fastener.kind === "screw");

  const v = $derived.by(() => {
    const rows = Math.max(1, spec.rows), per = Math.max(1, spec.per_row);
    const gw = (per - 1) * spec.a1, gh = (rows - 1) * spec.a2;
    const h1 = Math.max(spec.member1.h, gh + 20);
    const a4 = (spec.member1.h - gh) / 2;
    const h2 = !steel && spec.member2 ? spec.member2.h : 0;
    // lungimea vizibilă a piesei 1: de la stânga grupului până la capăt (a3)
    const left = Math.max(gw / 2 + 1.2 * h1, 2 * spec.a1, 120);
    const right = gw / 2 + spec.a3;
    const spanX = left + right;
    const k = Math.min((EW - 110) / spanX, (H - 110) / Math.max(h1, 60), (H - 110) / Math.max(h2 * 0.9, 1));
    const cx = 40 + left * k;
    const cy = 52 + (h1 * k) / 2 + 10;
    const top = cy - (spec.member1.h * k) / 2, bot = cy + (spec.member1.h * k) / 2;
    const endX = cx + right * k;
    const xs = Array.from({ length: per }, (_, i) => cx + (i - (per - 1) / 2) * spec.a1 * k);
    const ys = Array.from({ length: rows }, (_, j) => cy + (j - (rows - 1) / 2) * spec.a2 * k);
    const r = Math.min(Math.max(2.2, (spec.fastener.d * k) / 2), 9);
    return { rows, per, k, cx, cy, top, bot, endX, xs, ys, r, a4, h2, gw };
  });

  // secțiunea: straturile pe grosime (de la stânga la dreapta)
  type Layer = { w: number; kind: "timber1" | "timber2" | "steel"; label: string };
  const layers = $derived.by<Layer[]>(() => {
    const t1 = spec.member1.t, t2 = spec.member2?.t ?? 0;
    const pt = "plate_t" in spec.joint ? spec.joint.plate_t : 0;
    switch (spec.joint.kind) {
      case "timber_single": return [{ w: t1, kind: "timber1", label: `t1 = ${t1}` }, { w: t2, kind: "timber2", label: `t2 = ${t2}` }];
      case "timber_double": return [{ w: t1, kind: "timber1", label: `t1 = ${t1}` }, { w: t2, kind: "timber2", label: `t2 = ${t2}` }, { w: t1, kind: "timber1", label: `t1 = ${t1}` }];
      case "steel_single": return [{ w: pt, kind: "steel", label: `tₛ = ${pt}` }, { w: t1, kind: "timber1", label: `t = ${t1}` }];
      case "steel_outer": return [{ w: pt, kind: "steel", label: `tₛ = ${pt}` }, { w: t1, kind: "timber1", label: `t2 = ${t1}` }, { w: pt, kind: "steel", label: `tₛ = ${pt}` }];
      case "steel_center": {
        const s = Math.max((t1 - pt) / 2, 1);
        return [{ w: s, kind: "timber1", label: `t1 = ${fmtNum(s, 0)}` }, { w: pt, kind: "steel", label: `tₛ = ${pt}` }, { w: s, kind: "timber1", label: `t1 = ${fmtNum(s, 0)}` }];
      }
    }
  });
  const sec = $derived.by(() => {
    const total = layers.reduce((a, l) => a + Math.max(l.w, 4), 0);
    const ks = Math.min(170 / total, 2.2);
    let x = EW + 40;
    const out = layers.map((l) => {
      const w = Math.max(l.w, 4) * ks;
      const o = { ...l, x, w };
      x += w;
      return o;
    });
    const x0 = EW + 40, x1 = x;
    // tija: cuiele / șuruburile intră din stânga cu lungimea lor; buloanele trec prin tot
    const len = nail && spec.fastener.length > 0 ? Math.min(spec.fastener.length * ks, x1 - x0 + 4) : x1 - x0 + 16;
    return { out, x0, x1, ks, len, planes: out.slice(1).map((l) => l.x) };
  });
  const SY0 = 70, SY1 = 250, FY = (SY0 + SY1) / 2;
  const fill = (k: Layer["kind"]) => (k === "steel" ? "#9aa7b4" : k === "timber1" ? "#e3c9a2" : "#efe2cf");
</script>

<svg viewBox="0 0 {W} {H}" width="100%" style="max-height:340px" role="img" aria-label="Schița cotată a îmbinării">
  <defs>
    <marker id="arr" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" fill="#c0392b" /></marker>
    <marker id="tick" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="8" markerHeight="8" orient="auto"><path d="M2 8L8 2" stroke="#555" stroke-width="1.4" /></marker>
    <clipPath id="elev-clip"><rect x="0" y="24" width={EW + 10} height={H - 24} /></clipPath>
  </defs>
  <text x="40" y="18" font-size="12" font-weight="600" fill="#333">În planul îmbinării{label ? ` · ${label}` : ""}</text>

  <!-- piesa 2 (lemn-lemn) -->
  {#if v.h2 > 0}
    <g clip-path="url(#elev-clip)"><g transform="rotate({-spec.angle_deg} {v.cx} {v.cy})">
      <rect x={v.cx - 260} y={v.cy - (v.h2 * v.k) / 2} width={520} height={v.h2 * v.k} fill="#efe2cf" stroke="#a98b62" />
    </g></g>
    <text x={v.cx + 90} y={H - 8} font-size="10" fill="#8a6d45">piesa 2 · h = {spec.member2?.h} · la α față de piesa 1</text>
  {/if}
  <!-- piesa 1 -->
  <rect x={30} y={v.top} width={v.endX - 30} height={v.bot - v.top} fill="#e3c9a2" fill-opacity="0.9" stroke="#8a5a2b" />
  <line x1={30} y1={v.top} x2={30} y2={v.bot} stroke="#8a5a2b" stroke-dasharray="3 3" />
  <text x={36} y={v.top + 13} font-size="10" fill="#6b4a25">piesa 1 → fibrele în lungul ei</text>
  {#if steel}
    <rect x={v.xs[0] - Math.max(spec.a1 * v.k, 14)} y={v.top - 6} width={v.xs[v.xs.length - 1] - v.xs[0] + 2 * Math.max(spec.a1 * v.k, 14)} height={v.bot - v.top + 12} fill="#9aa7b4" fill-opacity="0.35" stroke="#5c6b7a" stroke-dasharray="5 3" />
    <text x={v.xs[0] - Math.max(spec.a1 * v.k, 14)} y={v.bot + 18} font-size="10" fill="#5c6b7a">placă de oțel{spec.both_faces ? " (pe ambele fețe)" : ""}</text>
  {/if}
  <!-- tijele -->
  {#each v.ys as y}{#each v.xs as x}<circle cx={x} cy={y} r={v.r} fill="#2b2b2b" />{/each}{/each}
  <text x={v.cx} y={v.bot + 32} font-size="11" text-anchor="middle" fill="#333">{v.rows} {v.rows === 1 ? "rând" : "rânduri"} × {v.per} {v.per === 1 ? "tijă" : "tije"} = {v.rows * v.per}{spec.both_faces ? ` pe fiecare față (${2 * v.rows * v.per} total)` : ""} · Ø{spec.fastener.d}</text>

  <!-- cote orizontale: a1 și a3 -->
  {#if v.per > 1}
    <line x1={v.xs[0]} y1={v.top - 16} x2={v.xs[1]} y2={v.top - 16} stroke="#555" marker-start="url(#tick)" marker-end="url(#tick)" />
    <text x={v.xs[1] - v.xs[0] > 50 ? (v.xs[0] + v.xs[1]) / 2 : v.xs[0] - 4} y={v.top - 20} font-size="10" text-anchor={v.xs[1] - v.xs[0] > 50 ? "middle" : "end"} fill="#333">a1 = {spec.a1}</text>
    {#if v.per > 2 && v.xs[v.xs.length - 1] - v.xs[1] > 44}
      <line x1={v.xs[1]} y1={v.top - 16} x2={v.xs[v.xs.length - 1]} y2={v.top - 16} stroke="#999" stroke-dasharray="2 2" />
      <text x={(v.xs[1] + v.xs[v.xs.length - 1]) / 2} y={v.top - 20} font-size="10" text-anchor="middle" fill="#777">{v.per - 2} × a1</text>
    {/if}
  {/if}
  <line x1={v.xs[v.xs.length - 1]} y1={v.top - 30} x2={v.endX} y2={v.top - 30} stroke="#555" marker-start="url(#tick)" marker-end="url(#tick)" />
  <text x={v.endX + 4} y={v.top - 27} font-size="10" fill="#333">a3 = {spec.a3}</text>
  {#each v.xs as x}<line x1={x} y1={v.top - 34} x2={x} y2={v.top} stroke="#ccc" stroke-width="0.6" />{/each}
  <line x1={v.endX} y1={v.top - 34} x2={v.endX} y2={v.top} stroke="#ccc" stroke-width="0.6" />

  <!-- cote verticale: a4 și a2 -->
  <line x1={v.endX + 18} y1={v.top} x2={v.endX + 18} y2={v.ys[0]} stroke="#555" marker-start="url(#tick)" marker-end="url(#tick)" />
  <text x={v.endX + 18 + 4} y={(v.top + v.ys[0]) / 2 + 3} font-size="10" fill="#333">a4 = {fmtNum(v.a4, 0)}</text>
  {#if v.rows > 1}
    <line x1={v.endX + 18} y1={v.ys[0]} x2={v.endX + 18} y2={v.ys[1]} stroke="#555" marker-start="url(#tick)" marker-end="url(#tick)" />
    <text x={v.endX + 18 + 4} y={(v.ys[0] + v.ys[1]) / 2 + 3} font-size="10" fill="#333">a2 = {spec.a2}</text>
  {/if}
  <line x1={v.endX + 18 + 52} y1={v.top} x2={v.endX + 18 + 52} y2={v.bot} stroke="#555" marker-start="url(#tick)" marker-end="url(#tick)" />
  <text x={v.endX + 18 + 56} y={v.cy + 3} font-size="10" fill="#333">h = {spec.member1.h}</text>

  <!-- unghiul -->
  {#if v.h2 > 0 && spec.angle_deg > 0}
    {@const R = 46}
    <path d="M {v.cx - R} {v.cy} A {R} {R} 0 0 1 {v.cx - R * Math.cos((spec.angle_deg * Math.PI) / 180)} {v.cy + R * Math.sin((spec.angle_deg * Math.PI) / 180)}" fill="none" stroke="#7a5" stroke-width="1.4" />
    <text x={v.cx - R - 36} y={v.cy + 18} font-size="11" fill="#4a7a2a">α = {spec.angle_deg}°</text>
  {/if}

  <!-- forțele pe grup -->
  <line x1={v.endX + 4} y1={v.bot + 46} x2={v.endX + 54} y2={v.bot + 46} stroke="#c0392b" stroke-width="2" marker-end="url(#arr)" />
  <text x={v.endX + 58} y={v.bot + 50} font-size="11" fill="#c0392b">N</text>
  <line x1={v.endX + 4} y1={v.bot + 46} x2={v.endX + 4} y2={v.bot + 6} stroke="#c0392b" stroke-width="2" marker-end="url(#arr)" />
  <text x={v.endX + 8} y={v.bot + 14} font-size="11" fill="#c0392b">V</text>

  <!-- secțiunea prin tijă -->
  <text x={EW + 40} y="18" font-size="12" font-weight="600" fill="#333">Secțiune prin tijă</text>
  {#each sec.out as l}
    <rect x={l.x} y={SY0} width={l.w} height={SY1 - SY0} fill={fill(l.kind)} stroke={l.kind === "steel" ? "#5c6b7a" : "#8a5a2b"} />
  {/each}
  {#each sec.out as l, i}
    <text x={l.x + l.w / 2} y={SY1 + 16 + (i % 2) * 12} font-size="10" text-anchor="middle" fill="#333">{l.label}</text>
  {/each}
  {#each sec.planes as px}
    <line x1={px} y1={SY0 - 14} x2={px} y2={SY1 + 4} stroke="#c0392b" stroke-dasharray="4 3" />
  {/each}
  <text x={sec.planes[0] ?? sec.x0} y={SY0 - 18} font-size="10" text-anchor="middle" fill="#c0392b">{sec.planes.length} {sec.planes.length === 1 ? "plan" : "planuri"} de forfecare</text>
  <!-- tija -->
  <rect x={sec.x0 - (nail ? 4 : 8)} y={FY - Math.max(spec.fastener.d * sec.ks, 2) / 2} width={sec.len} height={Math.max(spec.fastener.d * sec.ks, 2)} fill="#3a3a3a" />
  {#if nail}
    <rect x={sec.x0 - 6} y={FY - Math.max(spec.fastener.d * sec.ks * 1.1, 4)} width="3" height={2 * Math.max(spec.fastener.d * sec.ks * 1.1, 4)} fill="#3a3a3a" />
    <text x={sec.x0} y={SY0 - 34} font-size="10" fill="#555">{spec.fastener.kind === "screw" ? "șurub" : "cui"} {spec.fastener.d}×{spec.fastener.length}</text>
  {:else}
    {#each [sec.x0 - 10, sec.x1 + 4] as wx}<rect x={wx} y={FY - 12} width="6" height="24" fill="#555" />{/each}
    <text x={sec.x0} y={SY0 - 34} font-size="10" fill="#555">{spec.fastener.kind === "bolt" ? "bulon" : "dorn"} Ø{spec.fastener.d}</text>
  {/if}
</svg>
