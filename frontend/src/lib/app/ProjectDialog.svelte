<script lang="ts">
  import Tabs from "../ui/Tabs.svelte";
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
  <Tabs bind:value={store.projectTab} tabs={TABS} />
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
