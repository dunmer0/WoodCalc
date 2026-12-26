<script lang="ts">
  // Import DXF în structura 3D: alegi fișierul, unitățile, planul și grupa de secțiuni pe strat.
  import Hint from "../ui/Hint.svelte";
  import { guessLayer, importDxf, parseDxf, type DxfData, type LayerMap } from "./dxf";
  import type { StructureSpec } from "./structure3d";

  let { spec, surfaceLoads, onimported }: {
    spec: StructureSpec;
    surfaceLoads: () => StructureSpec["surfaces"][number]["loads"];
    onimported?: (msg: string) => void;
  } = $props();

  let data = $state<DxfData | null>(null);
  let fileName = $state("");
  let error = $state<string | null>(null);
  let scale = $state(0.001);
  let plane = $state<"xyz" | "xz" | "yz">("xyz");
  let tol = $state(5);
  let hinged = $state(false);
  let baseSupports = $state(true);
  let faces = $state(true);
  let replace = $state(true);
  let layers = $state<Record<string, LayerMap>>({});
  let done = $state<string | null>(null);

  const flat = $derived(!!data && data.lines.every((l) => Math.abs(l.a[2]) < 1e-9 && Math.abs(l.b[2]) < 1e-9) && data.faces.every((f) => f.pts.every((p) => Math.abs(p[2]) < 1e-9)));
  const count = (layer: string) => (data?.lines.filter((l) => l.layer === layer).length ?? 0) + (data?.faces.filter((f) => f.layer === layer).length ?? 0);

  async function pick(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    if (!f) return;
    error = null; done = null;
    try {
      const d = parseDxf(await f.text());
      if (!d.lines.length && !d.faces.length) throw new Error("Desenul nu are linii, polilinii sau 3DFACE în spațiul model.");
      data = d;
      fileName = f.name;
      if (d.unit) scale = d.unit;
      const names = spec.sections.map((s) => s.name);
      layers = Object.fromEntries(d.layers.map((l) => [l, guessLayer(l, names)]));
      plane = "xyz";
    } catch (err) {
      data = null;
      error = err instanceof Error ? err.message : String(err);
    }
  }

  function apply() {
    if (!data) return;
    if (replace) {
      spec.nodes = []; spec.bars = []; spec.supports = []; spec.surfaces = []; spec.bar_loads = []; spec.node_loads = [];
      spec.grid = undefined;
      spec.template.kind = "free";
    }
    const r = importDxf(spec, $state.snapshot(data) as DxfData, { scale, plane: flat ? plane : "xyz", layers: $state.snapshot(layers), tol: tol / 1000, hinged, baseSupports, faces, surfaceLoads });
    done = `Importat din ${fileName}: ${r.bars} bare, ${r.surfaces} suprafețe, ${r.supports} reazeme noi.`;
    onimported?.(done);
  }
</script>

<div class="dxf">
  <label class="file"><span>Fișier DXF (ASCII)</span><input type="file" accept=".dxf" onchange={pick} /></label>
  {#if error}<p class="bad small">{error}</p>{/if}
  {#if data}
    <p class="muted small">
      {data.lines.length} segmente, {data.faces.length} fețe 3DFACE, {data.layers.length} straturi.
      {#if Object.keys(data.skipped).length}Ignorate: {Object.entries(data.skipped).map(([k, v]) => `${v} ${k}`).join(", ")}.{/if}
    </p>
    <div class="grid">
      <label><span>Unitățile desenului</span>
        <select bind:value={scale}>
          <option value={0.001}>mm</option><option value={0.01}>cm</option><option value={1}>m</option><option value={0.0254}>inch</option>
        </select>
      </label>
      {#if flat}
        <label><span>Desen 2D, pus în planul</span>
          <select bind:value={plane}>
            <option value="xyz">XY (plan, z = 0)</option>
            <option value="xz">XZ (vedere din față: y desenului = Z)</option>
            <option value="yz">YZ (vedere laterală: y desenului = Z)</option>
          </select>
        </label>
      {/if}
      <label><span>Toleranță noduri [mm]</span><input type="number" min="1" step="1" bind:value={tol} /></label>
    </div>
    <table class="layers">
      <thead><tr><th>Strat</th><th>Entități</th><th>Grupa de secțiuni</th></tr></thead>
      <tbody>
        {#each data.layers as l (l)}
          <tr>
            <td>{l}</td>
            <td class="num">{count(l)}</td>
            <td>
              <select value={String(layers[l])} onchange={(e) => { const v = e.currentTarget.value; layers[l] = v === "auto" || v === "skip" ? v : Number(v); }}>
                <option value="auto">după direcție (stâlp / grindă / căprior)</option>
                {#each spec.sections as s, k (k)}<option value={String(k)}>{s.name}</option>{/each}
                <option value="skip">nu importa</option>
              </select>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <label class="check"><input type="checkbox" bind:checked={hinged} /> capete de bare articulate</label>
    <label class="check"><input type="checkbox" bind:checked={baseSupports} /> reazeme articulate la nodurile de pe cota cea mai joasă</label>
    {#if data.faces.length}<label class="check"><input type="checkbox" bind:checked={faces} /> fețele 3DFACE devin suprafețe de încărcare</label>{/if}
    <label class="check"><input type="checkbox" bind:checked={replace} /> înlocuiește modelul actual (altfel se adaugă)</label>
    <button class="dark small" onclick={apply}>Importă</button>
    {#if done}<p class="ok small">{done}</p>{/if}
  {/if}
  <Hint>Se citesc liniile, poliliniile (2D și 3D) și fețele 3DFACE din spațiul model; blocurile (INSERT) nu se explodează, explodează-le în CAD înainte de salvare. Liniile care se termină pe o altă bară o împart (îmbinare în T); liniile care doar se încrucișează rămân separate.</Hint>
</div>

<style>
  .dxf { display: flex; flex-direction: column; gap: 8px; align-items: flex-start; }
  .file { display: flex; flex-direction: column; gap: 4px; }
  .layers { border-collapse: collapse; font-size: 13px; }
  .layers th, .layers td { padding: 3px 8px; border-bottom: 1px solid var(--line, #e3e6ea); text-align: left; }
  .layers .num { text-align: right; }
  .check { display: flex; gap: 6px; align-items: center; font-size: 13px; }
</style>
