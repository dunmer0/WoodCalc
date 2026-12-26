<script lang="ts">
  // Calea elementului deschis (categorie › nume) și întoarcerea la planul clădirii când elementul vine din plan.
  import { select, store } from "../project.svelte";
  import DesignTools from "../design/DesignTools.svelte";

  const p = $derived(store.project);
  const v = $derived(store.view);
  const CATEGORY = { building: "Clădire", element: "Elemente simple", roof: "Acoperiș", truss: "Acoperiș", wall: "Pereți și planșee", floor: "Pereți și planșee", joint: "Îmbinări", structure: "Structuri 3D" } as const;

  /** Id-ul elementului deschis, ca să vedem dacă e pus în planul clădirii. */
  const fromPlan = $derived.by(() => {
    const b = p.building;
    if (!b) return false;
    if (v.kind === "wall") return b.walls.some((x) => x.wall === p.walls[v.index]?.id);
    if (v.kind === "floor") return (b.floors ?? []).some((x) => x.floor === p.floors[v.index]?.id);
    if (v.kind === "element") return (b.beams ?? []).some((x) => x.element === p.elements[v.index]?.id);
    return false;
  });
</script>

<div class="crumb-row">
<nav class="crumb muted small" aria-label="Cale">
  {#if fromPlan}
    <button class="link small" onclick={() => select("building")}>Clădire › Plan pe niveluri</button>
    <span>› din plan</span>
  {:else}
    <span>{v.kind === "joint" && p.joints[v.index]?.foundation ? "Fundații" : CATEGORY[v.kind]}</span>
  {/if}
</nav>
<DesignTools />
</div>

<style>
  .crumb-row { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .crumb { display: flex; gap: 6px; align-items: center; margin-bottom: 4px; }
</style>
