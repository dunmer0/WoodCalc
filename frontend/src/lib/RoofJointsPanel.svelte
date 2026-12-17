<script lang="ts">
  // Îmbinările șarpantei: ancorele cosoroabei, cleștii, înnădirea căpriorului.
  import BoltGroupForm from "./BoltGroupForm.svelte";
  import FastenerForm from "./FastenerForm.svelte";
  import JointReportView from "./JointReportView.svelte";
  import { pct, utilClass, type RafterJoint, type RoofJointResult, type RoofJoints } from "./types";

  let { joints = $bindable(), results, selected = $bindable(), rafterJoint, collar }: {
    joints: RoofJoints; results: RoofJointResult[]; selected: number; rafterJoint: RafterJoint; collar: boolean;
  } = $props();
  const cur = $derived(results[selected] ?? results[0]);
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
    <p class="hint">{cur.description}</p>
    <JointReportView report={cur.report} />
  {/if}
{:else}
  <p class="muted">Nicio îmbinare calculată.</p>
{/if}

<div class="form-stack">
  <fieldset>
    <legend>Ancorele cosoroabei</legend>
    <FastenerForm bind:fastener={joints.anchor.fastener} kinds={["bolt", "screw"]} />
    <p class="hint">Tija trece prin cosoroabă (pe înălțime) și e prinsă în centura de beton; betonul se ia ca placă groasă (EC5 8.10, o tăietură). Forfecarea vine din împingere și vânt (⊥ fibre), smulgerea din ridicare (strivire sub șaibă + ruperea tijei). Distanța dintre ancore se dă la „Date șarpantă”. Ancorarea în beton (SR EN 1992-4) nu se verifică aici.</p>
  </fieldset>
  {#if collar}
    <fieldset>
      <legend>Clești – căprior (la fiecare capăt)</legend>
      <label class="inline"><input type="checkbox" bind:checked={joints.collar_double} /> Clești dubli: o scândură pe fiecare față a căpriorului (două tăieri), fiecare de b/2</label>
      <BoltGroupForm bind:group={joints.collar} />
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
      <p class="hint">Grupul e centrat pe pană și preia momentul de pe reazem, forța tăietoare și forța axială; lungimea de suprapunere = (tije pe rând − 1)·a<sub>1</sub> + 2·a<sub>3</sub>.</p>
    </fieldset>
  {/if}
  <label class="inline" title="NP 005-2022 4.5.1"><input type="checkbox" bind:checked={joints.seismic} /> Îmbinări disipative (NP 005, DCM/DCH): verificarea ierarhizării ductil / fragil</label>
</div>

<style>
  tr.active td { background: #eef4fb; }
  .sub { font-size: 14px; margin: 14px 0 6px; }
</style>
