<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  import { expandable } from "../ui/expandable";
  // Îmbinările șarpantei: ancorele cosoroabei, cleștii, înnădirea căpriorului.
  import BoltGroupForm from "../joints/BoltGroupForm.svelte";
  import FastenerForm from "../joints/FastenerForm.svelte";
  import JointReportView from "../joints/JointReportView.svelte";
  import JointSketch from "../joints/JointSketch.svelte";
  import RafterTieSketch from "./RafterTieSketch.svelte";
  import { defaultRafterTie } from "../project.svelte";
  import { RAFTER_TIES, pct, utilClass, type RafterJoint, type RoofJointResult, type RoofJoints, defaultFastener } from "../types";

  let { joints = $bindable(), results, selected = $bindable(), rafterJoint, collar, ridgeHinge = false, slope = 30, rafterH = 180, plate = { b: 150, h: 150 }, purlin = { b: 150, h: 200 } }: {
    joints: RoofJoints; results: RoofJointResult[]; selected: number; rafterJoint: RafterJoint; collar: boolean; ridgeHinge?: boolean;
    slope?: number; rafterH?: number; plate?: { b: number; h: number }; purlin?: { b: number; h: number };
  } = $props();
  const cur = $derived(results[selected] ?? results[0]);
  $effect(() => {
    joints.rafter_tie ??= defaultRafterTie();
  });
  function pickTie(model: string) {
    const t = RAFTER_TIES.find((x) => x.model === model);
    if (!t || !joints.rafter_tie) return;
    Object.assign(joints.rafter_tie, { model: t.model, width: t.width, plate_t: t.plate_t, nails_rafter: t.nails_rafter, nails_support: t.nails_support });
  }
</script>

{#if results.length}
  <table class="input mono small">
    <thead><tr><th>Îmbinare</th><th>Alcătuire</th><th>Utilizare</th></tr></thead>
    <tbody>
      {#each results as r, i}
        <tr class:active={i === selected}>
          <td><button class="link" onclick={() => (selected = i)}>{r.name}</button></td>
          <td class="muted">{r.report.title}</td>
          <td class={utilClass(r.report.max_utilization)}>{pct(r.report.max_utilization)}</td>
        </tr>
      {/each}
    </tbody>
  </table>
  {#if cur}
    <h3 class="sub">{cur.name}</h3>
    <Hint>{cur.description}</Hint>
    {#if cur.name.startsWith("Ancoră căprior") && joints.rafter_tie}
      {@const onPlate = cur.name.includes("cosoroabă")}
      <figure class="panel" use:expandable><RafterTieSketch tie={joints.rafter_tie} {slope} {rafterH} support={onPlate ? "cosoroabă" : "pană"} supportB={onPlate ? plate.b : purlin.b} supportH={onPlate ? plate.h : purlin.h} /></figure>
    {/if}
    <figure class="panel" use:expandable><JointSketch spec={cur.spec} label={cur.name} /></figure>
    <JointReportView report={cur.report} />
  {/if}
{:else}
  <p class="muted">Nicio îmbinare calculată.</p>
{/if}

<div class="form-stack">
  <fieldset>
    <legend>Ancorele cosoroabei</legend>
    <FastenerForm bind:fastener={joints.anchor.fastener} kinds={["bolt", "screw"]} />
    <Hint>Tija trece prin cosoroabă (pe înălțime) și e prinsă în centura de beton; betonul se ia ca placă groasă (EC5 8.10, o tăietură). Forfecarea vine din împingere și vânt (⊥ fibre), smulgerea din ridicare (strivire sub șaibă + ruperea tijei). Distanța dintre ancore se dă la „Date șarpantă”. Ancorarea în beton (SR EN 1992-4) nu se verifică aici.</Hint>
  </fieldset>
  {#if collar}
    <fieldset>
      <legend>Clești – căprior (la fiecare capăt)</legend>
      <label class="inline"><input type="checkbox" bind:checked={joints.collar_double} /> Clești dubli: o scândură pe fiecare față a căpriorului (două tăieri), fiecare de b/2</label>
      <BoltGroupForm bind:group={joints.collar} />
    </fieldset>
  {/if}
  {#if ridgeHinge}
    <fieldset>
      <legend>Coama: căpriorii (panourile) cap în cap</legend>
      <label class="inline"><input type="checkbox" checked={!!joints.ridge} onchange={(e) => (joints.ridge = e.currentTarget.checked ? { fastener: { ...defaultFastener("screw"), d: 6, length: 160 }, rows: 1, per_row: 2, a1: 60, a2: 30, a3: 100 } : null)} /> Verifică prinderea de la coamă</label>
      {#if joints.ridge}
        <BoltGroupForm bind:group={joints.ridge} />
        <Hint>Tijele de pe o legătură piesă–piesă (la panou: fiecare talpă, 2 fețe × piesele de pe față). Compresiunea în lungul căpriorului trece prin contact; tijele preiau tăietoarea din articulație (încărcări nesimetrice: zăpadă (ii), vânt) și eventuala întindere.</Hint>
      {/if}
    </fieldset>
  {/if}
  {#if rafterJoint.kind === "gerber" || rafterJoint.kind === "over_purlin"}
    <fieldset>
      <legend>Eclisele înnădirii căpriorului (pe fiecare bucată)</legend>
      <div class="grid"><label><span>Grosimea unei eclise [mm]</span><input type="number" min="10" bind:value={joints.splice_side_t} /></label></div>
      <BoltGroupForm bind:group={joints.splice} />
    </fieldset>
  {/if}
  {#if rafterJoint.kind === "overlap"}
    <fieldset>
      <legend>Petrecerea căpriorilor peste pană</legend>
      <BoltGroupForm bind:group={joints.overlap} />
      <Hint>Grupul e centrat pe pană și preia momentul de pe reazem, forța tăietoare și forța axială; lungimea de suprapunere = (tije pe rând − 1)·a<sub>1</sub> + 2·a<sub>3</sub>.</Hint>
    </fieldset>
  {/if}
  {#if joints.rafter_tie}
    <fieldset>
      <legend>Ancore metalice de căprior (la cosoroabă și la pane)</legend>
      <div class="grid">
        <label class="inline"><input type="checkbox" bind:checked={joints.rafter_tie.enabled} /> Se verifică</label>
        <label><span>Model</span>
          <select value={joints.rafter_tie.model} onchange={(e) => pickTie(e.currentTarget.value)}>
            {#each RAFTER_TIES as t}<option value={t.model}>{t.model}</option>{/each}
            {#if !RAFTER_TIES.some((t) => t.model === joints.rafter_tie?.model)}<option value={joints.rafter_tie.model}>{joints.rafter_tie.model || "personalizat"}</option>{/if}
          </select>
        </label>
        <label><span>Cuie pe căprior</span><input type="number" min="1" max="30" bind:value={joints.rafter_tie.nails_rafter} /></label>
        <label><span>Cuie pe cosoroabă / pană</span><input type="number" min="1" max="30" bind:value={joints.rafter_tie.nails_support} /></label>
        <label><span>Ancore pe căprior la un reazem</span>
          <select bind:value={joints.rafter_tie.per_rafter}><option value={1}>1 (o față)</option><option value={2}>2 (ambele fețe)</option></select>
        </label>
        <label class="inline"><input type="checkbox" bind:checked={joints.rafter_tie.at_purlins} /> Și la pane</label>
        <label><span>Tablă: lățime × grosime [mm]</span>
          <span class="pair"><input type="number" min="10" bind:value={joints.rafter_tie.width} /><input type="number" min="0.5" step="0.5" bind:value={joints.rafter_tie.plate_t} /></span>
        </label>
        <label><span>Găuri Ø [mm] · f<sub>u</sub> tablă [N/mm²]</span>
          <span class="pair"><input type="number" min="2" step="0.5" bind:value={joints.rafter_tie.hole_d} /><input type="number" min="200" bind:value={joints.rafter_tie.f_u} /></span>
        </label>
      </div>
      <FastenerForm bind:fastener={joints.rafter_tie.fastener} kinds={["nail_ring", "nail_smooth", "screw"]} />
      <Hint>Banda perforată (ex. LK1/LK2, tablă DX51D zincată, cuie ancoră Ø4 sau șuruburi Ø5 după ETA-22/0631) preia ridicarea din vânt: forța e reacțiunea negativă a căpriorului pe reazem. Cuiele se verifică pe fiecare latură (oțel subțire – lemn, EC5 8.9), banda la întindere pe secțiunea netă. Distanțele dintre găuri sunt ale piesei, deci nu se mai compară cu EC5; capacitatea declarată de producător are prioritate.</Hint>
    </fieldset>
  {/if}
  <label class="inline" title="NP 005-2022 4.5.1"><input type="checkbox" bind:checked={joints.seismic} /> Îmbinări disipative (NP 005, DCM/DCH): verificarea ierarhizării ductil / fragil</label>
</div>

<style>
  tr.active td { background: #eef4fb; }
  .sub { font-size: 14px; margin: 14px 0 6px; }
  .pair { display: flex; gap: 6px; }
  .pair input { width: 50%; }
</style>
