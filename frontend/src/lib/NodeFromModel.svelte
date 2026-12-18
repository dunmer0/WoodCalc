<script lang="ts">
  // Creează un nod detaliat (modulul de noduri) dintr-un nod al fermei / șarpantei: piesele,
  // secțiunile, unghiurile, tijele și eforturile pe acțiuni se iau din model.
  import { modelNodeCandidates, nodeFromModel, type ModelSource, type NodeCandidate } from "./nodes";
  import { newJoint, store } from "./project.svelte";
  import { shoeFromModel, shoeJointFromModel } from "./shoe";

  let { source }: { source: () => ModelSource } = $props();
  let cands = $state<NodeCandidate[]>([]);
  let chosen = $state("");
  let error = $state("");
  let busy = $state(false);

  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    const src = source();
    const key = JSON.stringify(src);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      lastKey = key;
      try {
        cands = await modelNodeCandidates(src);
        if (!cands.some((c) => c.id === chosen)) chosen = cands[0]?.id ?? "";
        error = "";
      } catch (e) {
        cands = [];
        error = String(e);
      }
    }, 300);
  });

  async function create() {
    if (!chosen) return;
    busy = true;
    try {
      let j;
      if (cands.find((c) => c.id === chosen)?.shoe) {
        j = shoeJointFromModel(await shoeFromModel(source(), chosen));
      } else {
        const r = await nodeFromModel(source(), chosen);
        j = newJoint(r.name);
        j.mode = "actions";
        j.node = { spec: r.input.spec, forces: r.input.forces, direct: [], actions: r.input.actions, notes: r.notes };
      }
      const p = store.project;
      p.joints.push(j);
      store.selectedJoint = p.joints.length - 1;
      store.selectedRoof = null; store.selectedTruss = null; store.selectedWall = null;
      error = "";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<fieldset class="panel">
  <legend>Nod detaliat sau papuc metalic</legend>
  {#if cands.length}
    <div class="grid">
      <label><span>Nodul</span>
        <select bind:value={chosen}>{#each cands as c}<option value={c.id}>{c.label}</option>{/each}</select>
      </label>
      <button onclick={create} disabled={busy || !chosen}>Creează nodul la Îmbinări</button>
    </div>
    <p class="hint">Se copiază piesele (secțiuni, unghiuri), tijele și eforturile pe acțiuni ale modelului în acest moment; papucii pornesc de la șablonul cu placă de bază și rigidizări. Dacă modifici modelul, creează nodul din nou.</p>
  {:else if !error}
    <p class="muted small">Nu sunt noduri de detaliat în model.</p>
  {/if}
  {#if error}<p class="bad">{error}</p>{/if}
</fieldset>
