<script lang="ts">
  // Modificarea mai multor rânduri odată (noduri, bare, încărcări): fiecare câmp arată valoarea comună
  // sau „diferite”, iar ce schimbi se scrie în toate rândurile selectate.
  import { barName, type Dir, type StructureSpec } from "./structure3d";
  import { DIRS, editText, newBarLoad, writeCells, type Col, type TableModel } from "./structureTable";
  import type { Action } from "../types";
  import { parseNum } from "../util";

  let { model, rows, spec, actions, onmsg }: { model: TableModel; rows: number[]; spec: StructureSpec; actions: Action[]; onmsg?: (text: string, bad: boolean) => void } = $props();

  const cols = $derived(model.cols.filter((c) => c.bulk));
  const live = $derived(rows.filter((k) => k < model.count()));
  /** Valoarea comună a rândurilor; null = diferite */
  const common = (c: Col) => { const v = live.length ? c.get(live[0]) : ""; return live.every((k) => c.get(k) === v) ? v : null; };
  function set(c: Col, text: string) {
    if (!text.trim() && !c.nullable) return;
    const r = writeCells(model, live, c, text);
    onmsg?.(editText(model, r), r.errors.length > 0);
  }

  let action = $state(0);
  let q = $state("-1");
  let dir = $state<Dir>("z");
  function addLoads() {
    const v = parseNum(q);
    if (v === null) { onmsg?.(`„${q}” nu e un număr.`, true); return; }
    for (const k of live) spec.bar_loads.push(newBarLoad(Math.min(action, actions.length - 1), k, v, dir));
    onmsg?.(live.length === 1 ? `Am pus încărcarea pe ${barName(spec, live[0])}.` : `Am pus încărcarea pe ${live.length} bare.`, false);
  }
</script>

<div class="bulk small">
  {#each cols as c (c.id)}
    {@const v = common(c)}
    {#if c.type === "bool"}
      <label class="inline" title={c.title}><input type="checkbox" checked={v === "da"} indeterminate={v === null} onchange={(e) => set(c, e.currentTarget.checked ? "da" : "nu")} /> {c.label}</label>
    {:else}
      <label title={c.title}><span>{c.label}</span>
        {#if c.type === "select"}
          <select value={v ?? ""} onchange={(e) => set(c, e.currentTarget.value || "-")}>
            {#if v === null}<option value="" disabled>diferite</option>{/if}
            {#each new Set([...(v ? [v] : []), ...(c.options?.() ?? [])]) as o}<option value={o}>{o}</option>{/each}
            {#if v === ""}<option value="">—</option>{/if}
          </select>
        {:else}
          <input inputmode="decimal" value={v ?? ""} placeholder={v === null ? "diferite" : ""} onchange={(e) => { set(c, e.currentTarget.value); e.currentTarget.value = common(c) ?? ""; }} />
        {/if}
      </label>
    {/if}
  {/each}
  {#if model.kind === "bars" && actions.length}
    <div class="load">
      <strong>Încărcare pe fiecare bară</strong>
      <select bind:value={action} aria-label="Acțiunea">{#each actions as a, k}<option value={k}>{a.name}</option>{/each}</select>
      <input class="q" inputmode="decimal" bind:value={q} aria-label="q [kN/m]" /> kN/m pe
      <select bind:value={dir} aria-label="Direcția">{#each DIRS as d}<option value={d.id}>{d.long}</option>{/each}</select>
      <button class="outline small" onclick={addLoads}>Adaugă</button>
    </div>
  {/if}
</div>

<style>
  .bulk { display: grid; grid-template-columns: repeat(auto-fill, minmax(112px, 1fr)); gap: 6px 8px; align-items: end; }
  .bulk input:not([type="checkbox"]), .bulk select { width: 100%; min-height: 0; padding: 4px 6px; }
  .load { grid-column: 1 / -1; display: flex; flex-wrap: wrap; gap: 5px; align-items: center; border-top: 1px solid var(--soft); padding-top: 6px; }
  .load strong { flex-basis: 100%; }
  .load select, .load input.q { width: auto !important; max-width: 150px; }
  .load input.q { width: 60px !important; }
</style>
