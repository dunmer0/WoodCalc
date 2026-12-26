<script lang="ts">
  // Bara de stare din fila Model 3D: indiciul uneltei, planul de lucru, pasul, prinderile,
  // încărcările afișate și starea verificării modelului. Valorile stau în ModelOptions.
  import Icon from "../model/Icon.svelte";
  import { fmtNum } from "../types";
  import type { ModelOptions } from "./modelOptions.svelte";

  interface Props {
    o: ModelOptions;
    /** Numele uneltei active și indiciul ei */
    label: string;
    hint: string;
    busy: boolean;
    /** Unealta își alege singură planul (z = planeZ) */
    fixedPlane: boolean;
    planeZ: number;
    /** Valorile propuse pentru planul de lucru: niveluri sau axe */
    planeValues: number[];
    /** Există un desen de fundal de care se pot prinde punctele */
    backdrops: boolean;
    actions: { name: string }[];
    /** Câte observații are verificarea modelului și câte sunt erori */
    issues: number;
    errors: number;
    oncheck: () => void;
  }
  let { o, label, hint, busy, fixedPlane, planeZ, planeValues, backdrops, actions, issues, errors, oncheck }: Props = $props();
</script>

<footer class="status small">
  <span class="hint" title={hint}><strong>{label}:</strong> {hint}{busy ? " · se calculează…" : ""}</span>
  {#if fixedPlane}<span class="muted" title="Planul vine din opțiunile uneltei">Plan z = {fmtNum(planeZ)} m</span>{:else}
  <label class="inline small">Plan de lucru
    <select bind:value={o.planeKind} onchange={() => (o.planeValue = planeValues[0] ?? 0)}>
      <option value="z">nivel (z =)</option><option value="x">ax X (x =)</option><option value="y">ax Y (y =)</option>
    </select>
    <select value={o.planeValue} onchange={(e) => (o.planeValue = Number(e.currentTarget.value))} aria-label="Valoarea planului">
      {#each planeValues as v}<option value={v}>{fmtNum(v)} m</option>{/each}
      {#if !planeValues.includes(o.planeValue)}<option value={o.planeValue}>{fmtNum(o.planeValue)} m</option>{/if}
    </select>
    <input class="num" type="number" step="0.1" bind:value={o.planeValue} aria-label="Altă valoare a planului" />
  </label>
  {/if}
  <label class="inline small">Pas <select bind:value={o.snapStep}><option value={0.01}>1 cm</option><option value={0.05}>5 cm</option><option value={0.1}>10 cm</option><option value={0.25}>25 cm</option><option value={0.5}>50 cm</option></select></label>
  <details class="snaps small up">
    <summary>Prinderi</summary>
    <div class="pop">
      <span class="muted">Mereu: nod, grilă, mijlocul barei, punct pe bară (la pas, de la capătul cel mai apropiat).</span>
      <label class="inline"><input type="checkbox" bind:checked={o.snaps.perp} /> perpendicular pe o bară</label>
      <label class="inline"><input type="checkbox" bind:checked={o.snaps.par} /> paralel cu o bară</label>
      <label class="inline"><input type="checkbox" bind:checked={o.snaps.ext} /> prelungirea unei bare</label>
      {#if backdrops}<label class="inline"><input type="checkbox" bind:checked={o.snaps.bg} /> liniile din fundal</label>{/if}
    </div>
  </details>
  <label class="inline small">Încărcări afișate
    <select value={o.shownLoads ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); o.shownLoads = v < 0 ? null : v; }}>
      <option value={-1}>niciuna</option>
      {#each actions as a, ai}<option value={ai}>{a.name}</option>{/each}
    </select>
  </label>
  <button class="ghost small state" class:bad={errors > 0} class:some={!errors && issues > 0} onclick={oncheck} title="Noduri nelegate, bare suprapuse, zone instabile"><Icon name="check" size={16} />{issues ? (issues === 1 ? "o observație" : `${issues} observații`) : "model în regulă"}</button>
</footer>

<style>
  .snaps { position: relative; }
  .snaps summary { cursor: pointer; padding: 3px 8px; border: 1px solid var(--line); border-radius: 6px; }
  .snaps .pop { position: absolute; z-index: 30; top: 100%; left: 0; margin-top: 4px; background: #fff; border: 1px solid var(--line); border-radius: 6px; padding: 8px; display: flex; flex-direction: column; gap: 4px; width: 260px; box-shadow: 0 6px 20px rgba(0, 0, 0, .12); }
  .status select { min-height: 0; padding: 3px 6px; }
  .status { flex: none; display: flex; align-items: center; gap: 12px; min-height: 38px; padding: 3px 12px; border-top: 1px solid var(--line); }
  .status .hint { flex: 1; min-width: 0; color: var(--muted); line-height: 1.3; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
  .status .hint strong { color: var(--ink); }
  .status > :not(.hint) { flex: none; }
  .status :global(input.num), .status input { width: 58px; min-height: 0; padding: 3px 5px; }
  .status input[type="checkbox"] { width: auto; }
  .snaps.up .pop { top: auto; bottom: 100%; margin: 0 0 6px; }
  .state { display: inline-flex; align-items: center; gap: 5px; color: var(--ok) !important; min-height: 0; padding: 4px 6px; }
  .state.some { color: var(--warn) !important; }
  .state.bad { color: var(--bad) !important; }
</style>
