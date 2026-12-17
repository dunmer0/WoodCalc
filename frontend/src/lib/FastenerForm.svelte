<script lang="ts">
  // Datele unei tije: tip, diametru, lungime, oțel și parametrii specifici (șaibă, filet, fax,k).
  import { FASTENER_KINDS, STEEL_GRADES, defaultFastener, type Fastener, type FastenerKind } from "./types";

  let { fastener = $bindable(), kinds = null }: { fastener: Fastener; kinds?: FastenerKind[] | null } = $props();
  const list = $derived(kinds ? FASTENER_KINDS.filter((k) => kinds!.includes(k.id)) : FASTENER_KINDS);
  const nail = $derived(fastener.kind === "nail_smooth" || fastener.kind === "nail_ring");
  const long = $derived(fastener.kind === "bolt" || fastener.kind === "dowel");

  function setKind(k: FastenerKind) {
    fastener = defaultFastener(k);
  }
  const num = (v: string) => (v === "" ? null : Number(v));
</script>

<div class="grid">
  <label><span>Tijă</span>
    <select value={fastener.kind} onchange={(e) => setKind(e.currentTarget.value as FastenerKind)}>
      {#each list as k}<option value={k.id}>{k.label}</option>{/each}
    </select>
  </label>
  <label><span>d [mm]{fastener.kind === "screw" ? " (exterior)" : ""}</span><input type="number" step={nail ? 0.1 : 1} min="1" bind:value={fastener.d} /></label>
  {#if !long}
    <label><span>Lungime [mm]</span><input type="number" step="5" min="10" bind:value={fastener.length} /></label>
  {/if}
  <label><span>Oțel</span>
    <select value={fastener.f_u} onchange={(e) => (fastener.f_u = Number(e.currentTarget.value))}>
      {#each STEEL_GRADES as g}<option value={g.f_u}>{g.label}</option>{/each}
      {#if !STEEL_GRADES.some((g) => g.f_u === fastener.f_u)}<option value={fastener.f_u}>fu {fastener.f_u}</option>{/if}
    </select>
  </label>
  {#if nail || fastener.kind === "screw"}
    <label class="inline"><input type="checkbox" bind:checked={fastener.predrilled} /> Găuri pregătite</label>
    <label><span>Diametrul capului [mm] (gol = 2d)</span><input type="number" step="0.5" min="0" value={fastener.head_d ?? ""} oninput={(e) => (fastener.head_d = num(e.currentTarget.value))} /></label>
  {/if}
  {#if fastener.kind === "nail_ring"}
    <label><span>f<sub>ax,k</sub> [N/mm²] (producător)</span><input type="number" step="0.1" min="0" value={fastener.f_ax_k ?? ""} oninput={(e) => (fastener.f_ax_k = num(e.currentTarget.value))} /></label>
    <label><span>f<sub>head,k</sub> [N/mm²] (producător)</span><input type="number" step="0.1" min="0" value={fastener.f_head_k ?? ""} oninput={(e) => (fastener.f_head_k = num(e.currentTarget.value))} /></label>
  {/if}
  {#if fastener.kind === "screw"}
    <label><span>d<sub>1</sub> miez [mm] (gol = 0,65d)</span><input type="number" step="0.1" min="0" value={fastener.d_core ?? ""} oninput={(e) => (fastener.d_core = num(e.currentTarget.value))} /></label>
    <label><span>Lungime filetată [mm]</span><input type="number" step="5" min="0" value={fastener.thread_length ?? ""} oninput={(e) => (fastener.thread_length = num(e.currentTarget.value))} /></label>
  {/if}
  {#if fastener.kind === "bolt"}
    <label><span>Șaibă Ø [mm] (gol = 3d)</span><input type="number" step="1" min="0" value={fastener.washer_d ?? ""} oninput={(e) => (fastener.washer_d = num(e.currentTarget.value))} /></label>
  {/if}
</div>
