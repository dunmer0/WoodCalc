<script lang="ts">
  // Listele de dimensiuni din care alege dimensionarea (se păstrează pe calculator).
  import { defaultPrefs, parseList, savePrefs, type SizingPrefs } from "./sizing";

  let { prefs = $bindable() }: { prefs: SizingPrefs } = $props();
  const ROWS = [["solid", "widths", "Lemn masiv, b"], ["solid", "heights", "Lemn masiv, h"], ["glulam", "widths", "Lemn lamelat, b"], ["glulam", "heights", "Lemn lamelat, h"]] as const;

  function set(kind: "solid" | "glulam", dim: "widths" | "heights", text: string) {
    const l = parseList(text);
    if (l.length) prefs[kind][dim] = l;
    savePrefs(prefs);
  }
  function reset() {
    const d = defaultPrefs();
    prefs.solid = d.solid;
    prefs.glulam = d.glulam;
    savePrefs(prefs);
  }
</script>

<details>
  <summary class="small">Dimensiunile disponibile [mm]</summary>
  <div class="lists">
    {#each ROWS as [kind, dim, label]}
      <label><span>{label}</span><input value={prefs[kind][dim].join(" ")} onchange={(e) => { set(kind, dim, e.currentTarget.value); e.currentTarget.value = prefs[kind][dim].join(" "); }} /></label>
    {/each}
  </div>
  <button class="link small" onclick={reset}>Revino la listele inițiale</button>
</details>

<style>
  .lists { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin: 6px 0; }
  .lists input { width: 100%; box-sizing: border-box; }
  summary { cursor: pointer; }
</style>
