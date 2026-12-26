<script lang="ts">
  // „Date proiect”: tot ce e comun proiectului, într-un singur loc.
  import ActionsEditor from "./ActionsEditor.svelte";
  import BuildingSeismic from "../building/BuildingSeismic.svelte";
  import Modal from "../ui/Modal.svelte";
  import ProjectInfo from "./ProjectInfo.svelte";
  import ProjectLoads from "./ProjectLoads.svelte";
  import { store, type ProjectTab } from "../project.svelte";

  const TABS: { id: ProjectTab; label: string }[] = [
    { id: "info", label: "Identificare" },
    { id: "actions", label: "Acțiuni (CR 0)" },
    { id: "loads", label: "Zăpadă, vânt, seism" },
    { id: "seismic", label: "Seism global" },
  ];
</script>

<Modal bind:open={store.projectOpen} title="Date proiect" width={840}>
  <div role="tablist" class="tabs">
    {#each TABS as t}
      <button role="tab" aria-selected={store.projectTab === t.id} class:active={store.projectTab === t.id} onclick={() => (store.projectTab = t.id)}>{t.label}</button>
    {/each}
  </div>
  {#if store.projectTab === "info"}
    <ProjectInfo />
  {:else if store.projectTab === "actions"}
    <ActionsEditor />
  {:else if store.projectTab === "loads"}
    <ProjectLoads active={store.projectOpen} />
  {:else}
    <BuildingSeismic />
  {/if}
</Modal>
