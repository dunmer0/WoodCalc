<script lang="ts">
  // Adaugă un fundal: planul DXF (cu previzualizare, zona care interesează și punctul de reper) sau modelul IFC.
  import { untrack } from "svelte";
  import Hint from "../ui/Hint.svelte";
  import { round, type V3 } from "../structure/structure3d";
  import { fmtNum } from "../types";
  import { cropGeo } from "./build";
  import { decodeDxf, parseBackdropDxf } from "./dxf";
  import type { IfcReply } from "./ifc.worker";
  import { putGeo } from "./store";
  import { IFC_OFF, robustBox, segCross, visibleParts, type Backdrop, type BackdropGeo, type BackdropPlane } from "./types";

  let { levels, onadd, onclose }: { levels: number[]; onadd: (b: Backdrop) => void; onclose: () => void } = $props();

  let geo = $state.raw<BackdropGeo | null>(null);
  let kind = $state<"dxf" | "ifc">("dxf");
  let file = $state(""), name = $state(""), error = $state(""), busy = $state(""), done = $state("");
  let skipped = $state<Record<string, number>>({});
  let scale = $state(0.001);
  let guessed = $state(false);
  let plane = $state<BackdropPlane>("xy");
  let level = $state(0);
  let off = $state<string[]>([]);
  let keepXY = $state(true);
  let worker: Worker | null = null;

  /** Zona păstrată și punctul de reper, în unități de desen */
  type Rect = { x0: number; y0: number; x1: number; y1: number };
  let area = $state.raw<Rect | null>(null);
  let base = $state.raw<[number, number] | null>(null);
  /** Vederea: centrul (față de origin) și pixeli pe unitate */
  let view = $state.raw({ x: 0, y: 0, k: 1 });
  let canvas = $state<HTMLCanvasElement | null>(null);
  let size = $state({ w: 600, h: 440 });
  let dragging: { x: number; y: number; pan: boolean; v: { x: number; y: number; k: number } } | null = null;
  let live = $state.raw<Rect | null>(null);
  let snapPt = $state.raw<[number, number] | null>(null);

  const box = $derived(geo ? robustBox(geo) : null);
  const used = $derived<Rect | null>(area ?? (geo && box ? { x0: box[0][0] + geo.origin[0], y0: box[0][1] + geo.origin[1], x1: box[1][0] + geo.origin[0], y1: box[1][1] + geo.origin[1] } : null));

  async function pick(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    if (!f) return;
    worker?.terminate();
    geo = null; error = ""; done = ""; area = null; base = null; off = []; skipped = {}; file = f.name; plane = "xy";
    name = f.name.replace(/\.(dxf|ifc)$/i, "");
    busy = "Se citește fișierul…";
    try {
      if (/\.dwg$/i.test(f.name)) throw new Error("Fișierele DWG nu se pot citi direct: salvează desenul ca DXF din programul CAD (Save As → DXF).");
      const data = await f.arrayBuffer();
      if (/\.ifc$/i.test(f.name)) {
        kind = "ifc";
        const g = await readIfc(data);
        off = g.layers.filter((l) => IFC_OFF.includes(l));
        const [lo, hi] = robustBox(g);
        keepXY = Math.hypot(g.origin[0] + (lo[0] + hi[0]) / 2, g.origin[1] + (lo[1] + hi[1]) / 2) < 300;
        scale = 1;
        geo = g;
      } else {
        kind = "dxf";
        // un cadru pentru textul „se citește”
        await new Promise((r) => setTimeout(r, 30));
        const r = parseBackdropDxf(decodeDxf(data));
        off = r.off; skipped = r.skipped;
        const [lo, hi] = robustBox(r.geo), L = Math.hypot(hi[0] - lo[0], hi[1] - lo[1]);
        guessed = r.unit === null;
        scale = r.unit ?? (L > 3000 ? 0.001 : L > 300 ? 0.01 : 1);
        geo = r.geo;
        fit();
      }
    } catch (err) {
      error = err instanceof Error ? err.message : String(err);
    } finally {
      busy = "";
    }
  }
  function readIfc(data: ArrayBuffer): Promise<BackdropGeo> {
    return new Promise((ok, bad) => {
      const w = (worker = new Worker(new URL("./ifc.worker.ts", import.meta.url), { type: "module" }));
      w.onmessage = (e: MessageEvent<IfcReply>) => {
        const m = e.data;
        if ("progress" in m) { busy = `Se citesc elementele: ${m.progress[0]} din ${m.progress[1]}…`; return; }
        w.terminate();
        if ("geo" in m) ok(m.geo); else bad(new Error(m.error));
      };
      w.onerror = (e) => { w.terminate(); bad(new Error(e.message || "Modelul IFC nu s-a putut citi.")); };
      w.postMessage(data, [data]);
    });
  }
  $effect(() => () => worker?.terminate());

  // ---- previzualizarea desenului ----
  /** Încadrează zona aleasă (ca reperul să se nimerească ușor) sau tot desenul */
  function fit() {
    if (!geo) return;
    const o = geo.origin, [lo, hi] = area ? [[area.x0 - o[0], area.y0 - o[1]], [area.x1 - o[0], area.y1 - o[1]]] : robustBox(geo);
    view = { x: (lo[0] + hi[0]) / 2, y: (lo[1] + hi[1]) / 2, k: 0.94 * Math.min(size.w / Math.max(hi[0] - lo[0], 1e-6), size.h / Math.max(hi[1] - lo[1], 1e-6)) };
  }
  // dimensiunea reală a previzualizării se știe abia după ce apare
  $effect(() => { void [size.w, size.h]; untrack(fit); });
  const placed = () => ({ offLayers: off, offLevels: [] as string[] });
  const toPx = (x: number, y: number): [number, number] => [size.w / 2 + (x - geo!.origin[0] - view.x) * view.k, size.h / 2 - (y - geo!.origin[1] - view.y) * view.k];
  const toDraw = (px: number, py: number): [number, number] => [(px - size.w / 2) / view.k + view.x + geo!.origin[0], (size.h / 2 - py) / view.k + view.y + geo!.origin[1]];
  $effect(() => {
    if (!canvas || !geo || kind !== "dxf") return;
    const r = window.devicePixelRatio || 1, c = canvas.getContext("2d")!, P = geo.pos, S = geo.seg;
    canvas.width = size.w * r; canvas.height = size.h * r;
    c.setTransform(r, 0, 0, r, 0, 0);
    c.fillStyle = "#fff"; c.fillRect(0, 0, size.w, size.h);
    const { x, y, k } = view, w2 = size.w / 2, h2 = size.h / 2;
    c.strokeStyle = "#44505c"; c.lineWidth = 0.8;
    c.beginPath();
    for (const p of visibleParts(placed(), geo)) for (let q = p.seg[0]; q < p.seg[0] + p.seg[1]; q += 2) {
      const i = 3 * S[q], j = 3 * S[q + 1];
      c.moveTo(w2 + (P[i] - x) * k, h2 - (P[i + 1] - y) * k);
      c.lineTo(w2 + (P[j] - x) * k, h2 - (P[j + 1] - y) * k);
    }
    c.stroke();
    c.fillStyle = "#6b7684";
    for (const t of geo.texts) {
      const px = t.h * k;
      if (px < 5 || off.includes(geo.layers[t.layer])) continue;
      const [a, b] = toPx(t.p[0], t.p[1]);
      c.save(); c.translate(a, b); c.rotate((-t.rot * Math.PI) / 180);
      c.font = `${px / 0.716}px Arial`; c.textAlign = t.ax === 0 ? "left" : t.ax === 1 ? "right" : "center";
      c.fillText(t.s, 0, 0); c.restore();
    }
    const show = live ?? area;
    if (show) {
      const [ax, ay] = toPx(show.x0, show.y1), [bx, by] = toPx(show.x1, show.y0);
      c.fillStyle = "rgba(255,255,255,.65)";
      c.beginPath(); c.rect(0, 0, size.w, size.h); c.rect(ax, ay, bx - ax, by - ay); c.fill("evenodd");
      c.strokeStyle = "#2f7fe0"; c.lineWidth = 1.5; c.strokeRect(ax, ay, bx - ax, by - ay);
    }
    const mark = (p: [number, number], col: string, R: number) => {
      const [a, b] = toPx(...p);
      c.strokeStyle = col; c.lineWidth = 2; c.beginPath(); c.arc(a, b, R, 0, 7); c.moveTo(a - 2 * R, b); c.lineTo(a + 2 * R, b); c.moveTo(a, b - 2 * R); c.lineTo(a, b + 2 * R); c.stroke();
    };
    if (snapPt) mark(snapPt, "#d9822b", 4);
    mark(base ?? [used!.x0, used!.y0], "#c0392b", 6);
  });
  const at = (e: MouseEvent): [number, number] => { const r = canvas!.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
  /** Capătul de linie sau intersecția cea mai apropiată de cursor (10 px) */
  function near(m: [number, number]): [number, number] | null {
    const g = geo!, P = g.pos, S = g.seg, [mx, my] = toDraw(...m).map((v, k) => v - g.origin[k]), R = 10 / view.k;
    let best: [number, number] | null = null, bd = R;
    const close: number[] = [];
    const tryAt = (x: number, y: number) => { const d = Math.hypot(x - mx, y - my); if (d < bd) { bd = d; best = [x + g.origin[0], y + g.origin[1]]; } };
    for (const p of visibleParts(placed(), g)) for (let q = p.seg[0]; q < p.seg[0] + p.seg[1]; q += 2) {
      const i = 3 * S[q], j = 3 * S[q + 1];
      if (Math.min(P[i], P[j]) > mx + R || Math.max(P[i], P[j]) < mx - R || Math.min(P[i + 1], P[j + 1]) > my + R || Math.max(P[i + 1], P[j + 1]) < my - R) continue;
      tryAt(P[i], P[i + 1]); tryAt(P[j], P[j + 1]);
      if (close.length < 200) close.push(i, j);
    }
    for (let a = 0; a < close.length; a += 2) for (let c = a + 2; c < close.length; c += 2) {
      const X = segCross(P, close[a], close[a + 1], close[c], close[c + 1]);
      if (X) tryAt(...X);
    }
    return best;
  }
  function down(e: PointerEvent) {
    const [x, y] = at(e);
    dragging = { x, y, pan: e.button !== 0, v: view };
    canvas!.setPointerCapture(e.pointerId);
    e.preventDefault();
  }
  function move(e: PointerEvent) {
    const [x, y] = at(e);
    if (!dragging) { snapPt = near([x, y]); return; }
    if (dragging.pan) { view = { ...dragging.v, x: dragging.v.x - (x - dragging.x) / view.k, y: dragging.v.y + (y - dragging.y) / view.k }; return; }
    if (Math.hypot(x - dragging.x, y - dragging.y) < 5) return;
    const a = toDraw(dragging.x, dragging.y), b = toDraw(x, y);
    live = { x0: Math.min(a[0], b[0]), y0: Math.min(a[1], b[1]), x1: Math.max(a[0], b[0]), y1: Math.max(a[1], b[1]) };
  }
  function up(e: PointerEvent) {
    const d = dragging;
    dragging = null;
    if (!d || d.pan) return;
    if (live) {
      area = live; live = null;
      if (base && (base[0] < area.x0 || base[0] > area.x1 || base[1] < area.y0 || base[1] > area.y1)) base = null;
      fit();
      return;
    }
    // reperul se pune doar pe un punct din desen, ca etajele să se suprapună exact
    base = near(at(e)) ?? base;
  }
  function wheel(e: WheelEvent) {
    e.preventDefault();
    const [x, y] = at(e), f = Math.exp(-e.deltaY * 0.0015), k = view.k * f;
    const dx = (x - size.w / 2) / view.k, dy = (size.h / 2 - y) / view.k;
    view = { x: view.x + dx - dx / f, y: view.y + dy - dy / f, k };
  }
  /** Derularea paginii trebuie oprită, deci ascultătorul nu poate fi pasiv */
  function zoomable(c: HTMLCanvasElement) {
    c.addEventListener("wheel", wheel, { passive: false });
    return { destroy: () => c.removeEventListener("wheel", wheel) };
  }

  const toggle = (l: string) => (off = off.includes(l) ? off.filter((x) => x !== l) : [...off, l]);
  const layerCount = $derived.by(() => { const n = new Map<number, number>(); for (const p of geo?.parts ?? []) n.set(p.layer, (n.get(p.layer) ?? 0) + (p.tri[1] ? p.tri[1] / 3 : p.seg[1] / 2)); return n; });

  async function add() {
    if (!geo || !used) return;
    error = "";
    const g = kind === "dxf" && area ? cropGeo(geo, area) : geo;
    if (!g.seg.length) { error = "În zona aleasă nu e nicio linie."; return; }
    const { key, kept } = await putGeo(g);
    const lo = robustBox(g)[0];
    let b: V3 = [0, 0, 0], pos: V3 = [0, 0, 0];
    if (kind === "dxf") {
      const q = base ?? [used.x0, used.y0];
      b = [q[0], q[1], 0];
      pos = plane === "xy" ? [0, 0, level] : plane === "xz" ? [0, level, 0] : [level, 0, 0];
    } else if (!keepXY) b = [round(g.origin[0] + lo[0], 3), round(g.origin[1] + lo[1], 3), 0];
    onadd({
      id: crypto.randomUUID(), name: name.trim() || file, kind, data: key, visible: true, opacity: kind === "ifc" ? 0.25 : 0.8, color: kind === "ifc" ? "#8a97a5" : "#5d6b7a",
      scale, plane, base: b, pos, rot: 0, offLayers: [...off], offLevels: [], texts: true,
    });
    done = `Am pus „${name.trim() || file}” sub structură.${kind === "dxf" ? " Dacă în același desen mai e un plan, alege-i zona și reperul și adaugă-l la nivelul lui." : ""}${kept ? "" : " Fundalul e prea mare pentru salvarea automată: rămâne doar dacă salvezi proiectul în fișier."}`;
    if (kind === "ifc") { onclose(); return; }
    area = null; base = null;
    fit();
  }
</script>

<div class="imp">
  <label class="file"><span>Fișier DXF sau IFC</span><input type="file" accept=".dxf,.ifc,.dwg" onchange={pick} /></label>
  {#if busy}<p class="muted small" role="status">{busy}</p>{/if}
  {#if error}<p class="bad small" role="alert">{error}</p>{/if}
  {#if geo && used}
    <div class="cols" class:one={kind === "ifc"}>
      {#if kind === "dxf"}
        <div class="prev" bind:clientWidth={size.w} bind:clientHeight={size.h}>
          <canvas bind:this={canvas} use:zoomable style="width:{size.w}px; height:{size.h}px" onpointerdown={down} onpointermove={move} onpointerup={up} onpointerleave={() => (snapPt = null)} oncontextmenu={(e) => e.preventDefault()}></canvas>
        </div>
      {/if}
      <div class="side small">
        {#if kind === "dxf"}
          <p><strong>1. Trage un dreptunghi</strong> peste planul care te interesează. <strong>2. Click pe reper</strong>: un colț de perete sau o intersecție de axe (apare un marcaj portocaliu), care ajunge în (0; 0). La fiecare etaj alege același reper și planurile se suprapun.</p>
          <p>Zona: <strong>{fmtNum((used.x1 - used.x0) * scale)} × {fmtNum((used.y1 - used.y0) * scale)} m</strong> {#if area}<button class="link" onclick={() => { area = null; fit(); }}>tot desenul</button>{/if}</p>
        {/if}
        <label><span>Nume</span><input bind:value={name} /></label>
        {#if kind === "dxf"}
          <label><span>Unitatea desenului</span>
            <select bind:value={scale}><option value={0.001}>mm</option><option value={0.01}>cm</option><option value={0.1}>dm</option><option value={1}>m</option><option value={0.0254}>inch</option><option value={0.3048}>picior</option></select>
          </label>
          {#if guessed}<p class="muted">Desenul nu spune ce unitate are; am ales după mărime. Verifică dimensiunile zonei.</p>{/if}
          <label><span>Se pune ca</span>
            <select bind:value={plane}><option value="xy">plan (orizontal)</option><option value="xz">fațadă sau secțiune, din față (XZ)</option><option value="yz">fațadă sau secțiune, din lateral (YZ)</option></select>
          </label>
          <label><span>{plane === "xy" ? "La nivelul z [m]" : plane === "xz" ? "La y [m]" : "La x [m]"}</span><input type="number" step="0.05" list="bd-levels" bind:value={() => level, (v) => { if (Number.isFinite(v)) level = v; }} /></label>
          <datalist id="bd-levels">{#each levels as z}<option value={z}></option>{/each}</datalist>
        {:else}
          <p>{fmtNum(box![1][0] - box![0][0])} × {fmtNum(box![1][1] - box![0][1])} × {fmtNum(box![1][2] - box![0][2])} m, {geo.levels.length} niveluri: {geo.levels.map((l) => l.name).join(", ") || "–"}.</p>
          <label class="inline"><input type="checkbox" bind:checked={keepXY} /> păstrează coordonatele din fișier (altfel colțul modelului ajunge în 0; 0)</label>
        {/if}
        <strong>{kind === "ifc" ? "Elemente" : "Straturi"}</strong>
        <div class="lay">{#each geo.layers as l, k (l)}<label class="inline"><input type="checkbox" checked={!off.includes(l)} onchange={() => toggle(l)} /> {l} <span class="muted">{layerCount.get(k) ?? 0}</span></label>{/each}</div>
        {#if Object.keys(skipped).length}<p class="muted">Nu se desenează: {Object.entries(skipped).map(([k, v]) => `${v} × ${k}`).join(", ")}.</p>{/if}
        <div class="row"><button class="dark" onclick={add}>Pune sub structură</button> <button class="outline small" onclick={onclose}>Închide</button></div>
        {#if done}<p class="ok">{done}</p>{/if}
      </div>
    </div>
  {/if}
  <Hint>Din DXF se citesc liniile, poliliniile, arcele, curbele, blocurile, cotele și textele. Hașurile și corpurile solide nu. Rotița = zoom, click dreapta + trage = deplasare. Din IFC (2x3 sau 4) se iau toate elementele cu geometrie, pe niveluri și tipuri. Fundalul nu intră în calcul, în liste sau în planșe.</Hint>
</div>

<style>
  .imp { display: flex; flex-direction: column; gap: 8px; }
  .file { display: flex; flex-direction: column; gap: 4px; }
  .cols { display: grid; grid-template-columns: 1fr 300px; gap: 12px; }
  .cols.one { grid-template-columns: 1fr; }
  .prev { height: min(58vh, 520px); border: 1px solid var(--line); border-radius: 6px; overflow: hidden; }
  .prev canvas { display: block; cursor: crosshair; touch-action: none; }
  .side { display: flex; flex-direction: column; gap: 7px; }
  .side p { margin: 0; }
  .inline { display: flex; flex-direction: row; align-items: center; gap: 5px; margin: 0; }
  .lay { max-height: 170px; overflow: auto; border: 1px solid var(--line); border-radius: 6px; padding: 4px 6px; display: flex; flex-direction: column; gap: 4px; }
  .lay input { margin: 0; min-height: 0; }
  .row { display: flex; gap: 6px; }
  .ok { color: #2c7a4b; }
</style>
