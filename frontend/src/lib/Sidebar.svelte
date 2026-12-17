<script lang="ts">
  import { newBeam, newRafter, removeAction, store } from "./project.svelte";
  import { ACTION_KINDS, EXPOSURES, IMPORTANCE_CLASSES, pct, utilClass } from "./types";

  let editingActions = $state(false);
  const p = $derived(store.project);

  function addElement(kind: "rafter" | "beam") {
    const n = p.elements.length + 1;
    p.elements.push(kind === "rafter" ? newRafter(`Căprior C${n}`) : newBeam(`Grindă G${n}`));
    store.selected = p.elements.length - 1;
  }
  function removeElement(i: number) {
    if (p.elements.length <= 1) return;
    p.elements.splice(i, 1);
    store.selected = Math.max(0, Math.min(store.selected, p.elements.length - 1));
  }
  const addAction = () => p.actions.push({ name: `Q${p.actions.length + 1}`, kind: "imposed_residential", duration: null, exclusive_group: null });
  const sectionLabel = (i: number) => {
    const s = p.elements[i].beam.member.section;
    return `${s.b / 10}×${s.h / 10}`;
  };
</script>

<nav aria-label="Elemente" class="sidebar">
  <div class="side-title">Structură</div>
  {#each p.elements as el, i}
    <div class="tree-row">
      <button class="tree-item" class:active={i === store.selected} onclick={() => (store.selected = i)}>
        <span>{el.beam.name} · {sectionLabel(i)}</span>
        {#if el.lastUtil !== null}<span class="mono {utilClass(el.lastUtil)}">{pct(el.lastUtil)}</span>{/if}
      </button>
      {#if p.elements.length > 1}<button class="small ghost" aria-label="Șterge {el.beam.name}" onclick={() => removeElement(i)}>✕</button>{/if}
    </div>
  {/each}
  <div class="side-actions">
    <button class="dashed" onclick={() => addElement("rafter")}>+ Căprior</button>
    <button class="dashed" onclick={() => addElement("beam")}>+ Grindă</button>
  </div>

  <div class="side-title spaced">
    <span>Acțiuni (CR 0)</span>
    <button class="link small" onclick={() => (editingActions = !editingActions)}>{editingActions ? "gata" : "editează"}</button>
  </div>
  {#if editingActions}
    {#each p.actions as a, i}
      <div class="action-edit">
        <input aria-label="Nume acțiune" bind:value={a.name} />
        <select aria-label="Tip acțiune" bind:value={a.kind}>{#each ACTION_KINDS as k}<option value={k.id}>{k.label}</option>{/each}</select>
        <input aria-label="Grup exclusiv" placeholder="grup exclusiv" bind:value={a.exclusive_group} />
        <button class="small ghost" aria-label="Șterge acțiunea {a.name}" onclick={() => removeAction(i)}>✕</button>
      </div>
    {/each}
    <button class="dashed" onclick={addAction}>+ Acțiune</button>
  {:else}
    {#each p.actions as a}
      <div class="action-row">
        <span>{a.name}</span>
        <span class="muted small">{ACTION_KINDS.find((k) => k.id === a.kind)?.label}{a.exclusive_group ? ` · ${a.exclusive_group}` : ""}</span>
      </div>
    {/each}
  {/if}

  <div class="side-title spaced"><span>Zăpadă (CR 1-1-3/2012)</span></div>
  <div class="snow-edit">
    <label><span>s<sub>k</sub> [kN/m²]</span><input type="number" step="0.1" min="0" bind:value={p.snow.s_k} /></label>
    <label><span>Clasă importanță</span>
      <select bind:value={p.snow.importance}>{#each IMPORTANCE_CLASSES as c}<option value={c.id}>{c.label}</option>{/each}</select>
    </label>
    <label><span>Expunere</span>
      <select bind:value={p.snow.exposure}>{#each EXPOSURES as c}<option value={c.id}>{c.label}</option>{/each}</select>
    </label>
    <label><span>C<sub>t</sub></span><input type="number" step="0.05" min="0" bind:value={p.snow.c_t} /></label>
    <label class="inline"><input type="checkbox" bind:checked={p.snow.snow_guards} /> Parazăpezi / atic (μ ≥ 0,8)</label>
  </div>
</nav>

<style>
  .snow-edit { display: grid; gap: 6px; }
  .snow-edit label { display: grid; gap: 2px; font-size: 12px; }
  .snow-edit label.inline { display: flex; align-items: center; gap: 6px; }
</style>
