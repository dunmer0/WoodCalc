<script lang="ts">
  // Listă simplă de încărcări pe o bară (pe acțiuni): suprafață, liniară, pe porțiune, concentrată.
  import { DIRECTIONS, type Action, type ElementLoad, type LoadSpec } from "../types";

  let { loads = $bindable(), actions, length }: { loads: ElementLoad[]; actions: Action[]; length: number } = $props();

  type Kind = Exclude<LoadSpec["type"], "snow">;
  function setType(i: number, t: Kind) {
    const old = loads[i].load;
    const value = old.type === "snow" ? 1 : old.value;
    const direction = old.type === "snow" ? "gravity_projected" : old.direction;
    loads[i].load =
      t === "point"
        ? { type: "point", value, x: Math.round(length * 50) / 100, direction }
        : t === "line_range"
          ? { type: "line_range", value, value_end: null, x1: 0, x2: Math.round(length * 50) / 100, direction }
          : { type: t, value, direction };
  }
  const unit = (t: LoadSpec["type"]) => (t === "area" ? "kN/m²" : t === "point" ? "kN" : "kN/m");
  const add = () => loads.push({ action: 0, load: { type: "area", value: 0.5, direction: "gravity_length" } });
</script>

<table class="input">
  <thead><tr><th>Acțiune</th><th>Tip</th><th>Valoare</th><th>x [m] (x1 – x2)</th><th>Direcție</th><th></th></tr></thead>
  <tbody>
    {#each loads as l, i}
      {#if l.load.type !== "snow"}
        <tr>
          <td><select bind:value={l.action}>{#each actions as a, ai}<option value={ai}>{a.name}</option>{/each}</select></td>
          <td>
            <select value={l.load.type} onchange={(e) => setType(i, e.currentTarget.value as Kind)}>
              <option value="area">Pe suprafață</option><option value="line">Liniară</option><option value="line_range">Pe porțiune / trapez</option><option value="point">Concentrată</option>
            </select>
          </td>
          <td>
            <input type="number" step="0.05" aria-label="Valoare" bind:value={l.load.value} />
            {#if l.load.type === "line_range"}→ <input type="number" step="0.05" aria-label="Valoare la x2" placeholder={String(l.load.value)} bind:value={l.load.value_end} />{/if}
            <span class="muted small">{unit(l.load.type)}</span>
          </td>
          <td>
            {#if l.load.type === "point"}<input type="number" step="0.1" aria-label="x" bind:value={l.load.x} />
            {:else if l.load.type === "line_range"}<input type="number" step="0.1" aria-label="x1" bind:value={l.load.x1} /> – <input type="number" step="0.1" aria-label="x2" bind:value={l.load.x2} />{/if}
          </td>
          <td><select bind:value={l.load.direction}>{#each DIRECTIONS as d}<option value={d.id}>{d.label}</option>{/each}</select></td>
          <td><button class="small" aria-label="Șterge încărcarea" onclick={() => loads.splice(i, 1)}>✕</button></td>
        </tr>
      {/if}
    {/each}
  </tbody>
</table>
<button class="secondary" onclick={add}>+ Încărcare</button>
