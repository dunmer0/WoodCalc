<script lang="ts">
  // Îmbinarea unui nod din structura 3D: alegi alcătuirea (plăcuțe, cuie, șuruburi, buloane) și,
  // dacă nodul are bare în mai multe plane, planul; se creează un nod în „Îmbinări” cu piesele,
  // unghiurile și eforturile de la capetele barelor, pe acțiuni.
  import { newJoint, select, store } from "./project.svelte";
  import { structureNode, structureNodePlanes, type Node3dKind, type NodePlane, type StructureSpec } from "./structure3d";

  let { spec, node, structureId = "" }: { spec: StructureSpec; node: number; structureId?: string } = $props();
  const p = $derived(store.project);
  let planes = $state<NodePlane[]>([]);
  let plane = $state(0);
  let error = $state("");
  let busy = $state(false);

  const KINDS: { id: Node3dKind | "notch"; label: string; title: string }[] = [
    { id: "plates", label: "Plăcuțe metalice", title: "Plăcuțe de 2 mm pe ambele fețe, bătute în cuie cu profil" },
    { id: "nails", label: "Cuie", title: "Lemn pe lemn, cuie" },
    { id: "screws", label: "Șuruburi", title: "Lemn pe lemn, șuruburi pentru lemn" },
    { id: "bolts", label: "Buloane", title: "Lemn pe lemn, buloane M12" },
    { id: "notch", label: "Chertare", title: "Chertare (prag): în lucru" },
  ];

  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const key = JSON.stringify([spec.nodes, spec.bars, node]);
    void key;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        planes = await structureNodePlanes($state.snapshot(spec), $state.snapshot(p.actions), $state.snapshot(p.snow), $state.snapshot(p.wind), node);
        if (plane >= planes.length) plane = 0;
        error = planes.length ? "" : "Nodul are mai puțin de două bare care nu sunt în prelungire: nu e o îmbinare.";
      } catch (e) {
        planes = [];
        error = String(e);
      }
    }, 150);
  });

  async function create(kind: Node3dKind) {
    busy = true;
    try {
      const r = await structureNode($state.snapshot(spec), $state.snapshot(p.actions), $state.snapshot(p.snow), $state.snapshot(p.wind), node, planes[plane]?.normal ?? null, kind);
      const j = newJoint(r.name);
      j.mode = "actions";
      j.node = { spec: r.input.spec, forces: r.input.forces, direct: [], actions: r.input.actions, notes: r.notes };
      if (structureId) j.from3d = { structure: structureId, node, normal: planes[plane]?.normal ?? null, kind };
      p.joints.push(j);
      select("joint", p.joints.length - 1);
      error = "";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="nj">
  <h3>Îmbinare în nod</h3>
  {#if planes.length > 1}
    <label><span>Planul nodului</span>
      <select bind:value={plane}>{#each planes as pl, k}<option value={k}>{pl.label}</option>{/each}</select>
    </label>
  {:else if planes.length === 1}
    <p class="muted">{planes[0].label}</p>
  {/if}
  <div class="kinds">
    {#each KINDS as k}
      <button class="small outline" title={k.title} disabled={busy || !planes.length || k.id === "notch"} onclick={() => k.id !== "notch" && create(k.id)}>{k.label}</button>
    {/each}
  </div>
  <p class="muted">Se creează un nod în Îmbinări, cu piesele, unghiurile și eforturile de la capetele barelor pe fiecare acțiune. Tijele sunt propuse; le ajustezi acolo.</p>
  {#if error}<p class="bad">{error}</p>{/if}
</div>

<style>
  .nj { display: flex; flex-direction: column; gap: 6px; border-top: 1px solid var(--line, #e3e6ea); padding-top: 8px; margin-top: 6px; }
  .kinds { display: flex; flex-wrap: wrap; gap: 6px; }
</style>
