<script lang="ts">
  // Chertarea (prag): schița cu cotele, verificările EC5 pe combinații și datele.
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import Hint from "../ui/Hint.svelte";
  import { analyzeNotch, type StepReport } from "./notch";
  import { select, store } from "../project.svelte";
  import { DURATIONS, fmtNum, pct, utilClass, type MaterialEntry } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();
  const js = $derived(store.project.joints[store.view.index]);
  const ns = $derived(js?.notch);
  const actionList = $derived(ns?.actions ?? store.project.actions);
  let report = $state<StepReport | null>(null);
  let error = $state("");
  let tab: "results" | "data" = $state("results");
  let caseIdx = $state<number | null>(null);

  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!ns) return;
    const key = JSON.stringify([ns.spec, ns.forces, ns.direct, js.mode, actionList]);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      lastKey = key;
      const cur = js;
      try {
        const n = $state.snapshot(cur.notch!);
        const r = cur.mode === "actions" ? await analyzeNotch({ ...n, direct: [] }, $state.snapshot(actionList)) : await analyzeNotch({ ...n, forces: [] }, []);
        report = r;
        cur.lastUtil = r.max_utilization;
        error = "";
        if (caseIdx !== null && caseIdx >= r.cases.length) caseIdx = null;
      } catch (e) {
        report = null;
        error = String(e);
      }
    }, 200);
  });

  const shown = $derived(report ? caseIdx ?? report.governing : null);
  const groups = $derived.by(() => {
    if (!report) return [];
    const out = [{ title: "Alcătuire", checks: report.geometry.filter((c) => c.utilization > 0 || c.values.length) }];
    const c = shown !== null ? report.cases[shown] : undefined;
    if (c) out.push({ title: `${c.name} · N = ${fmtNum(c.n)} kN (compresiune)`, checks: c.checks });
    return out;
  });
  const src3d = $derived(js?.from3d ? (store.project.structures ?? []).findIndex((x) => x.id === js.from3d!.structure) : -1);

  // schița: piesa care primește orizontală, piesa comprimată venind din stânga sus sub unghiul α
  const sk = $derived.by(() => {
    if (!ns) return null;
    const s = ns.spec;
    const k = 0.8; // px / mm
    const W = 560, H = 400;
    const y0 = 210; // fața de sus a piesei care primește
    const h = s.chord_h * k;
    const tv = s.t_v * k;
    const a = (Math.min(Math.max(s.alpha_deg, 5), 85) * Math.PI) / 180;
    const xs = 330; // punctul de jos al pragului (adâncimea t_v), pe fața din spate
    const bS = (s.strut_h ?? 120) * k; // înălțimea piesei comprimate
    // fața frontală a pragului: de la (xs, y0 + tv) urcă spre fața de sus
    const tilt = s.kind === "front" ? a / 2 : a; // fața pragului față de verticală
    const xTop = xs + tv * Math.tan(tilt);
    const lv = s.l_v * k;
    const dx = -Math.cos(a), dy = -Math.sin(a), nx = Math.sin(a), ny = -Math.cos(a), L = 300, tx = xs, ty = y0 + tv;
    // capătul piesei comprimate urmează fața pragului: punctul de pe muchia de sus a piesei
    const fx = Math.sin(tilt), fy = -Math.cos(tilt);
    // tip + f·u = tip + n·bS + d·s  →  f·u − d·s = n·bS
    const det = fx * -dy - -dx * fy;
    const u = Math.abs(det) > 1e-9 ? (nx * bS * -dy - -dx * ny * bS) / det : bS;
    const ex = tx + fx * u, ey = ty + fy * u;
    return { W, H, y0, h, tv, a, xs, xTop, bS, lv, k, dx, dy, nx, ny, L, tx, ty, ex, ey };
  });
  const p = $derived(store.project);
</script>

{#if js && ns && sk}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{js.name}</h1>
      <span class="muted">chertare {ns.spec.kind === "front" ? "frontală" : "la călcâi"} · α = {fmtNum(ns.spec.alpha_deg, 1)}° · t_v = {fmtNum(ns.spec.t_v, 0)} mm</span>
    </div>
    {#if js.from3d}
      <div class="from3d small">
        {#if src3d >= 0}
          Din structura 3D „{p.structures?.[src3d]?.spec.name ?? ""}”, nodul {js.from3d.node + 1}.
          <button class="small outline" onclick={() => select("structure", src3d)}>↩ Deschide structura</button>
        {:else}<span class="muted">Structura 3D din care vine nodul a fost ștearsă.</span>{/if}
      </div>
    {/if}
    <div role="tablist" class="tabs">
      <button role="tab" aria-selected={tab === "results"} class:active={tab === "results"} onclick={() => (tab = "results")}>Rezultate</button>
      <button role="tab" aria-selected={tab === "data"} class:active={tab === "data"} onclick={() => (tab = "data")}>Date</button>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}
    <section class="panel">
      <svg viewBox="0 0 {sk.W} {sk.H}" class="sketch" role="img" aria-label="Schița chertării">
        <defs><marker id="arr" markerWidth="8" markerHeight="8" refX="6" refY="4" orient="auto"><path d="M0 0 L8 4 L0 8 Z" fill="#c0392b" /></marker></defs>
        <!-- piesa comprimată: urcă spre stânga sub unghiul α; capătul ei e tăiat după prag -->
        <path d="M{sk.tx} {sk.ty} L{sk.ex} {sk.ey} L{sk.tx + sk.nx * sk.bS + sk.dx * sk.L} {sk.ty + sk.ny * sk.bS + sk.dy * sk.L} L{sk.tx + sk.dx * sk.L} {sk.ty + sk.dy * sk.L} Z" fill="#e9d7bd" stroke="#8a6a44" />
        <!-- piesa care primește, cu pragul tăiat (desenată peste) -->
        <path d="M20 {sk.y0} L{sk.xs - sk.tv / Math.tan(sk.a)} {sk.y0} L{sk.xs} {sk.y0 + sk.tv} L{sk.xTop} {sk.y0} L{sk.W - 20} {sk.y0} L{sk.W - 20} {sk.y0 + sk.h} L20 {sk.y0 + sk.h} Z" fill="#f3e6d3" stroke="#8a6a44" />
        <!-- forța, în lungul piesei comprimate -->
        <line x1={sk.tx + sk.dx * (sk.L - 20) + sk.nx * sk.bS / 2} y1={sk.ty + sk.dy * (sk.L - 20) + sk.ny * sk.bS / 2} x2={sk.tx + sk.dx * (sk.L - 90) + sk.nx * sk.bS / 2} y2={sk.ty + sk.dy * (sk.L - 90) + sk.ny * sk.bS / 2} stroke="#c0392b" stroke-width="2.5" marker-end="url(#arr)" />
        <!-- cote -->
        <line x1={sk.xs + 8} y1={sk.y0} x2={sk.xs + 8} y2={sk.y0 + sk.tv} stroke="#2f7fe0" />
        <text x={sk.xs + 12} y={sk.y0 + sk.tv / 2 + 4} class="dim">t_v = {fmtNum(ns.spec.t_v, 0)}</text>
        <line x1={sk.xTop} y1={sk.y0 - 6} x2={Math.min(sk.xTop + sk.lv, sk.W - 22)} y2={sk.y0 - 6} stroke="#2f7fe0" />
        <text x={(sk.xTop + Math.min(sk.xTop + sk.lv, sk.W - 22)) / 2} y={sk.y0 - 10} class="dim" text-anchor="middle">l_v = {fmtNum(ns.spec.l_v, 0)}</text>
        <text x={sk.W - 26} y={sk.y0 + sk.h / 2} class="dim" text-anchor="end">h = {fmtNum(ns.spec.chord_h, 0)}</text>
        <text x="24" y={sk.y0 + sk.h - 8} class="lbl">{ns.names?.[1] ?? "Piesa care primește"} · {ns.spec.chord}</text>
        <text x="24" y="20" class="lbl">{ns.names?.[0] ?? "Piesa comprimată"} · {ns.spec.strut} · α = {fmtNum(ns.spec.alpha_deg, 1)}°</text>
      </svg>
      <p class="muted small">Schiță orientativă (fără scară pentru piesa comprimată). Lățimea de contact b = {fmtNum(ns.spec.b, 0)} mm.</p>
    </section>

    {#if tab === "results"}
      {#if report}
        <section class="panel">
          <h3>Ipoteze</h3>
          <table class="small">
            <thead><tr><th>Ipoteza</th><th>N [kN]</th><th>Utilizare</th></tr></thead>
            <tbody>
              {#each report.cases as c, i}
                <tr class:sel={shown === i}>
                  <td><button class="link" onclick={() => (caseIdx = i)}>{c.name}</button>{i === report.governing ? " (determinantă)" : ""}</td>
                  <td class="mono">{fmtNum(c.n)}</td>
                  <td class="mono {utilClass(c.max_utilization)}">{pct(c.max_utilization)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          {#each ns.notes ?? [] as n}<p class="muted small">{n}</p>{/each}
        </section>
      {/if}
    {:else}
      <section class="panel form">
        <div class="grid">
          <label><span>Forma pragului</span>
            <select bind:value={ns.spec.kind}><option value="front">frontal (fața împarte unghiul)</option><option value="heel">la călcâi (fața ⟂ pe piesa comprimată)</option></select>
          </label>
          <label><span>Piesa comprimată</span><select bind:value={ns.spec.strut}>{#each materials as mt}<option value={mt.id}>{mt.name}</option>{/each}</select></label>
          <label><span>Piesa care primește</span><select bind:value={ns.spec.chord}>{#each materials as mt}<option value={mt.id}>{mt.name}</option>{/each}</select></label>
          <label><span>Lățimea de contact b [mm]</span><input type="number" step="10" bind:value={ns.spec.b} /></label>
          <label><span>h piesa care primește [mm]</span><input type="number" step="10" bind:value={ns.spec.chord_h} /></label>
          <label><span>h piesa comprimată [mm] (schiță)</span><input type="number" step="10" bind:value={ns.spec.strut_h} /></label>
          <label><span>Unghiul dintre piese α [°]</span><input type="number" step="1" bind:value={ns.spec.alpha_deg} /></label>
          <label><span>Adâncimea pragului t_v [mm]</span><input type="number" step="5" bind:value={ns.spec.t_v} /></label>
          <label><span>Lemn în fața pragului l_v [mm]</span><input type="number" step="10" bind:value={ns.spec.l_v} /></label>
          <label><span>Clasa de serviciu</span><select bind:value={ns.spec.service_class}><option>SC1</option><option>SC2</option><option>SC3</option></select></label>
        </div>
        <Hint>Verificări: compresiune oblică pe fața pragului pentru ambele piese (EC5 (6.16), kc,90 = 1), forfecarea lemnului din fața pragului pe l_v ≤ 8·t_v (EC5 6.1.7, b_ef = kcr·b) și adâncimea t_v ≤ h/4 (α ≤ 50°) … h/6 (α ≥ 60°), după regulile uzuale din DIN EN 1995-1-1/NA. Piesele trebuie ținute în poziție (bulon, scoabă); legătura nu preia întindere.</Hint>
        <div class="grid">
          <label><span>Eforturi</span>
            <select bind:value={js.mode}><option value="actions">pe acțiuni (combinate CR 0)</option><option value="direct">ipoteze date direct</option></select>
          </label>
        </div>
        {#if js.mode === "actions"}
          <table class="small">
            <thead><tr><th>Acțiunea</th><th>N compresiune [kN]</th></tr></thead>
            <tbody>
              {#each actionList as a, i}
                <tr><td>{a.name}</td><td><input class="num" type="number" step="0.1" value={ns.forces[i] ?? 0} onchange={(e) => { ns.forces[i] = Number(e.currentTarget.value); }} /></td></tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <table class="small">
            <thead><tr><th>Ipoteza</th><th>Durata</th><th>N compresiune [kN]</th><th></th></tr></thead>
            <tbody>
              {#each ns.direct as c, i}
                <tr>
                  <td><input bind:value={c.name} /></td>
                  <td><select bind:value={c.duration}>{#each DURATIONS as d}<option value={d.id}>{d.label}</option>{/each}</select></td>
                  <td><input class="num" type="number" step="0.5" bind:value={c.n} /></td>
                  <td><button class="ghost small" aria-label="Șterge ipoteza" onclick={() => ns.direct.splice(i, 1)}>✕</button></td>
                </tr>
              {/each}
            </tbody>
          </table>
          <button class="outline small" onclick={() => ns.direct.push({ name: `Ipoteza ${ns.direct.length + 1}`, duration: "short_term", n: 10 })}>+ Ipoteză</button>
        {/if}
      </section>
    {/if}
  </main>
  <ChecksPanel {groups} />
{/if}

<style>
  .sketch { width: 100%; max-width: 640px; height: auto; display: block; }
  .dim { font: 11px ui-monospace, monospace; fill: #2f7fe0; }
  .lbl { font: 12px system-ui, sans-serif; fill: #4a3a28; }
  .from3d { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin: -4px 0 8px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 8px; }
  .form { display: flex; flex-direction: column; gap: 10px; }
</style>
