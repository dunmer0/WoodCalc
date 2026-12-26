<script lang="ts">
  // Golurile unui perete (uși, ferestre): poziție, dimensiuni, parapet, buiandrug. Folosit în planul
  // clădirii și în modelul 3D; pagina peretelui are și montanții de lângă gol.
  import { defaultVierendeel } from "../project.svelte";
  import { fmtNum, type WallSpec } from "../types";

  let { wall, hint = "" }: { wall: WallSpec; hint?: string } = $props();
  const r2 = (x: number) => Math.round(x * 100) / 100;
  function add() {
    const width = Math.min(0.9, Math.max(wall.length - 0.2, 0.1)), height = Math.min(2.1, wall.height - 0.1);
    // în primul loc liber de la mijloc spre capete
    const free = (x: number) => x >= 0 && x + width <= wall.length && wall.openings.every((o) => x + width + 0.1 <= o.x || x >= o.x + o.width + 0.1);
    const mid = (wall.length - width) / 2;
    let x = mid;
    for (let d = 0; d <= mid; d += 0.1) { const q = [mid - d, mid + d].find(free); if (q !== undefined) { x = q; break; } }
    wall.openings.push({ x: r2(x), width, height, king_studs: 1, jack_studs: 1, vierendeel: null });
  }
</script>

<div class="group-title">Goluri</div>
{#each wall.openings as o, i}
  <div class="opening">
    <div class="grid3">
      <label class="field"><span>x [m]</span><input type="number" step="0.05" bind:value={o.x} /></label>
      <label class="field"><span>lățime [m]</span><input type="number" step="0.05" bind:value={o.width} /></label>
      <label class="field"><span>sus [m]</span><input type="number" step="0.05" bind:value={o.height} title="de la talpa inferioară la buiandrug" /></label>
    </div>
    <div class="row">
      <label class="field"><span>parapet [m] (0 = ușă)</span><input type="number" step="0.05" min="0" value={o.sill ?? 0} oninput={(e) => (o.sill = Math.max(0, Number(e.currentTarget.value) || 0))} /></label>
      <span class="muted small">{(o.sill ?? 0) > 0 ? "fereastră" : "ușă"} · lumina {fmtNum(o.height - (o.sill ?? 0))} m</span>
    </div>
    <div class="row">
      <select aria-label="Buiandrug" value={o.vierendeel ? "v" : "beam"} onchange={(e) => { o.vierendeel = e.currentTarget.value === "v" ? defaultVierendeel(Math.max(wall.height - o.height - 0.1, 0.3)) : null; }}>
        <option value="beam">buiandrug grindă</option>
        <option value="v">rând de module (Vierendeel)</option>
      </select>
      <button class="ghost small" aria-label="Șterge golul" onclick={() => wall.openings.splice(i, 1)}>✕</button>
    </div>
  </div>
{:else}
  <p class="muted small">Fără goluri.{hint ? ` ${hint}` : ""}</p>
{/each}
<button class="dashed small add" onclick={add}>+ Gol</button>

<style>
  .opening { border: 1px solid var(--line); border-radius: 6px; padding: 6px; display: flex; flex-direction: column; gap: 6px; background: #fff; }
  .field { display: flex; flex-direction: column; gap: 3px; font-size: 12px; }
  .field span { color: var(--muted); }
  .field input { width: 100%; min-width: 0; }
  .grid3 { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 6px; }
  .row { display: flex; gap: 6px; align-items: center; justify-content: space-between; }
  .row select { flex: 1; min-width: 0; padding: 4px; border: 1px solid var(--line); border-radius: 5px; }
  .add { flex: none; min-height: 0; padding: 6px 12px; }
</style>
