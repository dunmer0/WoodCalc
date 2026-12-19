<script lang="ts">
  import { newNode } from "./nodes";
  import { newShoe } from "./shoe";
  import { newAssembly } from "./assembly";
  import { newBeam, newConnector, newFloor, newHipRoof, newJoint, newOutlineRoof, newPaecoRoof, newPaecoPartition, newPaecoWall, newRafter, newRoof, newTruss, newWall, removeAction, store } from "./project.svelte";
  import { ACTION_KINDS, EXPOSURES, fmtNum, pct, seismicCoefficient, utilClass } from "./types";

  let editingActions = $state(false);
  const p = $derived(store.project);

  function addElement(kind: "rafter" | "beam") {
    const n = p.elements.length + 1;
    p.elements.push(kind === "rafter" ? newRafter(`Căprior C${n}`) : newBeam(`Grindă G${n}`));
    store.selected = p.elements.length - 1;
    store.selectedRoof = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null;
    store.selectedTruss = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null;
  }
  function removeElement(i: number) {
    if (p.elements.length <= 1) return;
    p.elements.splice(i, 1);
    store.selected = Math.max(0, Math.min(store.selected, p.elements.length - 1));
  }
  function addRoof(paeco = false, hip = false, outline = false) {
    p.roofs.push(outline ? newOutlineRoof(`Șarpantă pe contur Ș${p.roofs.length + 1}`) : paeco ? newPaecoRoof(`Șarpantă PAECO ȘP${p.roofs.filter((r) => r.roof.panel).length + 1}`) : hip ? newHipRoof(`Șarpantă în 4 ape Ș${p.roofs.length + 1}`) : newRoof(`Șarpantă Ș${p.roofs.length + 1}`));
    store.selectedRoof = p.roofs.length - 1;
    store.selectedTruss = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null;
  }
  function addTruss(kind: "roof" | "parallel") {
    p.trusses.push(newTruss(kind, kind === "roof" ? `Fermă F${p.trusses.length + 1}` : `Grindă cu zăbrele Z${p.trusses.length + 1}`));
    store.selectedTruss = p.trusses.length - 1;
    store.selectedRoof = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null;
  }
  function removeTruss(i: number) {
    p.trusses.splice(i, 1);
    store.selectedTruss = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null;
  }
  function removeRoof(i: number) {
    p.roofs.splice(i, 1);
    store.selectedRoof = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null;
  }
  function addJoint() {
    p.joints.push(newJoint(`Îmbinare Î${p.joints.length + 1}`));
    store.selectedJoint = p.joints.length - 1;
    store.selectedWall = null; store.selectedFloor = null;
    store.selectedRoof = null;
    store.selectedTruss = null;
  }
  function addConnector() {
    p.joints.push(newConnector(`Conector C${p.joints.filter((j) => j.connector).length + 1}`));
    store.selectedJoint = p.joints.length - 1;
    store.selectedRoof = null; store.selectedTruss = null; store.selectedWall = null; store.selectedFloor = null;
  }
  function addNode() {
    p.joints.push(newNode(`Nod N${p.joints.filter((j) => j.node).length + 1}`));
    store.selectedJoint = p.joints.length - 1;
    store.selectedRoof = null; store.selectedTruss = null; store.selectedWall = null;
  }
  function addShoe() {
    p.joints.push(newShoe(`Papuc P${p.joints.filter((j) => j.shoe).length + 1}`));
    store.selectedJoint = p.joints.length - 1;
    store.selectedRoof = null; store.selectedTruss = null; store.selectedWall = null;
  }
  function addAssembly() {
    p.joints.push(newAssembly(`Piesă metalică M${p.joints.filter((j) => j.assembly).length + 1}`));
    store.selectedJoint = p.joints.length - 1;
    store.selectedRoof = null; store.selectedTruss = null; store.selectedWall = null;
  }
  function removeJoint(i: number) {
    p.joints.splice(i, 1);
    store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null;
  }
  const isPaeco = (w: (typeof p.walls)[number]) => w.wall.frame?.kind === "double" || w.group === "paeco";
  function addWall(kind: "tf" | "paeco" | "partition" = "tf") {
    const n = p.walls.filter((w) => (kind === "partition" ? w.group === "paeco" && w.wall.frame?.kind !== "double" : kind === "paeco" ? w.wall.frame?.kind === "double" : !isPaeco(w))).length + 1;
    p.walls.push(kind === "paeco" ? newPaecoWall(`Panou PAECO PP${n}`) : kind === "partition" ? newPaecoPartition(`Compartimentare PC${n}`) : newWall(`Perete P${n}`));
    store.selectedWall = p.walls.length - 1; store.selectedFloor = null;
    store.selectedRoof = null; store.selectedTruss = null; store.selectedJoint = null;
  }
  function openBuilding() {
    store.buildingOpen = true;
    store.selected = -1;
    store.selectedRoof = null; store.selectedTruss = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null;
  }
  function removeWall(i: number) {
    const id = p.walls[i].id;
    p.walls.splice(i, 1);
    if (p.building) p.building.walls = p.building.walls.filter((w) => w.wall !== id);
    store.selectedWall = null; store.selectedFloor = null;
  }
  function addFloor(panel: boolean) {
    p.floors.push(newFloor(p, `Planșeu PL${p.floors.length + 1}`, panel));
    store.selectedFloor = p.floors.length - 1;
    store.selectedWall = null; store.selectedRoof = null; store.selectedTruss = null; store.selectedJoint = null;
  }
  function removeFloor(i: number) {
    p.floors.splice(i, 1);
    store.selectedFloor = null;
  }
  const addAction = () => p.actions.push({ name: `Q${p.actions.length + 1}`, kind: "imposed_residential", duration: null, exclusive_group: null });
  const sectionLabel = (i: number) => {
    const s = p.elements[i].beam.member.section;
    return `${s.b / 10}×${s.h / 10}`;
  };
</script>

<!-- orice click în arbore închide planul clădirii, în afară de butonul lui -->
<nav aria-label="Elemente" class="sidebar" onclickcapture={(e) => { if (!(e.target as HTMLElement).closest("[data-building]")) store.buildingOpen = false; }}>
  <div class="side-title">Clădire</div>
  <div class="tree-row">
    <button data-building class="tree-item" class:active={store.buildingOpen} onclick={openBuilding}>
      <span>Plan pe niveluri</span>
      <span class="muted small">{p.building?.walls.length ?? 0} pereți</span>
    </button>
  </div>

  <div class="side-title spaced">Structură</div>
  {#each p.elements as el, i}
    <div class="tree-row">
      <button class="tree-item" class:active={store.selectedRoof === null && store.selectedTruss === null && store.selectedJoint === null && store.selectedWall === null && store.selectedFloor === null && i === store.selected} onclick={() => { store.selected = i; store.selectedRoof = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null; store.selectedTruss = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null; }}>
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

  <div class="side-title spaced">Șarpante</div>
  {#each p.roofs as r, i}
    {#if !r.roof.panel}
    <div class="tree-row">
      <button class="tree-item" class:active={store.selectedRoof === i} onclick={() => { store.selectedRoof = i; store.selectedTruss = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null; }}>
        <span>{r.roof.name}</span>
        {#if r.lastUtil !== null}<span class="mono {utilClass(r.lastUtil)}">{pct(r.lastUtil)}</span>{/if}
      </button>
      <button class="small ghost" aria-label="Șterge {r.roof.name}" onclick={() => removeRoof(i)}>✕</button>
    </div>
    {/if}
  {/each}
  <div class="side-actions">
    <button class="dashed" onclick={() => addRoof()}>+ Șarpantă pe scaune</button>
    <button class="dashed" onclick={() => addRoof(false, true)}>+ Șarpantă în 4 ape</button>
    <button class="dashed" onclick={() => addRoof(false, false, true)}>+ Șarpantă pe contur</button>
  </div>

  <div class="side-title spaced">Ferme</div>
  {#each p.trusses as t, i}
    <div class="tree-row">
      <button class="tree-item" class:active={store.selectedTruss === i} onclick={() => { store.selectedTruss = i; store.selectedRoof = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null; }}>
        <span>{t.truss.name}</span>
        {#if t.lastUtil !== null}<span class="mono {utilClass(t.lastUtil)}">{pct(t.lastUtil)}</span>{/if}
      </button>
      <button class="small ghost" aria-label="Șterge {t.truss.name}" onclick={() => removeTruss(i)}>✕</button>
    </div>
  {/each}
  <div class="side-actions">
    <button class="dashed" onclick={() => addTruss("roof")}>+ Fermă de acoperiș</button>
    <button class="dashed" onclick={() => addTruss("parallel")}>+ Grindă cu zăbrele</button>
  </div>

  <div class="side-title spaced">Îmbinări</div>
  {#each p.joints as j, i}
    <div class="tree-row">
      <button class="tree-item" class:active={store.selectedJoint === i} onclick={() => { store.selectedJoint = i; store.selectedRoof = null; store.selectedTruss = null; store.selectedWall = null; store.selectedFloor = null; }}>
        <span>{j.name}</span>
        {#if j.lastUtil !== null}<span class="mono {utilClass(j.lastUtil)}">{pct(j.lastUtil)}</span>{/if}
      </button>
      <button class="small ghost" aria-label="Șterge {j.name}" onclick={() => removeJoint(i)}>✕</button>
    </div>
  {/each}
  <div class="side-actions">
    <button class="dashed" onclick={addJoint}>+ Îmbinare cu tije</button>
    <button class="dashed" onclick={addConnector}>+ Colțar / papuc (ETA)</button>
  </div>
  <div class="side-actions">
    <button class="dashed" onclick={addNode}>+ Nod cu mai multe piese (placă, tije-arc)</button>
    <button class="dashed" onclick={addShoe}>+ Papuc metalic sudat (plăci, ancore)</button>
  </div>
  <div class="side-actions">
    <button class="dashed" onclick={addAssembly}>+ Piesă metalică liberă (editor plăci 3D)</button>
  </div>

  <div class="side-title spaced">Pereți timberframe</div>
  {#each p.walls as w, i}
    {#if !isPaeco(w)}
    <div class="tree-row">
      <button class="tree-item" class:active={store.selectedWall === i} onclick={() => { store.selectedWall = i; store.selectedFloor = null; store.selectedRoof = null; store.selectedTruss = null; store.selectedJoint = null; }}>
        <span>{w.wall.name}</span>
        {#if w.lastUtil !== null}<span class="mono {utilClass(w.lastUtil)}">{pct(w.lastUtil)}</span>{/if}
      </button>
      <button class="small ghost" aria-label="Șterge {w.wall.name}" onclick={() => removeWall(i)}>✕</button>
    </div>
    {/if}
  {/each}
  <div class="side-actions">
    <button class="dashed" onclick={() => addWall("tf")}>+ Perete</button>
  </div>

  <div class="side-title spaced">Panouri PAECO</div>
  {#each p.walls as w, i}
    {#if isPaeco(w)}
    <div class="tree-row">
      <button class="tree-item" class:active={store.selectedWall === i} onclick={() => { store.selectedWall = i; store.selectedFloor = null; store.selectedRoof = null; store.selectedTruss = null; store.selectedJoint = null; }}>
        <span>{w.wall.name}</span>
        {#if w.lastUtil !== null}<span class="mono {utilClass(w.lastUtil)}">{pct(w.lastUtil)}</span>{/if}
      </button>
      <button class="small ghost" aria-label="Șterge {w.wall.name}" onclick={() => removeWall(i)}>✕</button>
    </div>
    {/if}
  {/each}
  <div class="side-actions">
    <button class="dashed" onclick={() => addWall("paeco")}>+ Perete PAECO</button>
    <button class="dashed" onclick={() => addWall("partition")}>+ Compartimentare</button>
  </div>
  {#each p.floors as f, i}
    <div class="tree-row">
      <button class="tree-item" class:active={store.selectedFloor === i} onclick={() => { store.selectedFloor = i; store.selectedWall = null; store.selectedRoof = null; store.selectedTruss = null; store.selectedJoint = null; }}>
        <span>{f.floor.name}</span>
        {#if f.lastUtil !== null}<span class="mono {utilClass(f.lastUtil)}">{pct(f.lastUtil)}</span>{/if}
      </button>
      <button class="small ghost" aria-label="Șterge {f.floor.name}" onclick={() => removeFloor(i)}>✕</button>
    </div>
  {/each}
  <div class="side-actions">
    <button class="dashed" onclick={() => addFloor(false)}>+ Planșeu dulapi</button>
    <button class="dashed" onclick={() => addFloor(true)}>+ Planșeu panouri</button>
  </div>
  {#each p.roofs as r, i}
    {#if r.roof.panel}
    <div class="tree-row">
      <button class="tree-item" class:active={store.selectedRoof === i} onclick={() => { store.selectedRoof = i; store.selectedTruss = null; store.selectedJoint = null; store.selectedWall = null; store.selectedFloor = null; }}>
        <span>{r.roof.name}</span>
        {#if r.lastUtil !== null}<span class="mono {utilClass(r.lastUtil)}">{pct(r.lastUtil)}</span>{/if}
      </button>
      <button class="small ghost" aria-label="Șterge {r.roof.name}" onclick={() => removeRoof(i)}>✕</button>
    </div>
    {/if}
  {/each}
  <div class="side-actions">
    <button class="dashed" onclick={() => addRoof(true)}>+ Șarpantă din panouri</button>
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

  <div class="side-title spaced">
    <span>Încărcări proiect</span>
    <button class="link small" onclick={() => (store.loadsOpen = true)}>editează</button>
  </div>
  <div class="action-row">
    <span>Zăpadă</span>
    <span class="muted small">s<sub>k</sub> {fmtNum(p.snow.s_k)} · cls. {p.snow.importance} · {EXPOSURES.find((x) => x.id === p.snow.exposure)?.label.split(" ")[0]}</span>
  </div>
  <div class="action-row">
    <span>Vânt</span>
    <span class="muted small">q<sub>b</sub> {fmtNum(p.wind.q_b)} · teren {p.wind.terrain} · z<sub>e</sub> {fmtNum(p.wind.z_e, 1)} m</span>
  </div>
  <div class="action-row">
    <span>Seism</span>
    <span class="muted small">{#if p.seismic?.enabled}a<sub>g</sub> {fmtNum(p.seismic.site.a_g)}g · q {fmtNum(p.seismic.site.q, 1)} · c {fmtNum(seismicCoefficient(p.seismic.site), 3)}{:else}nu se verifică{/if}</span>
  </div>
</nav>
