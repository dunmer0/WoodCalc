<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  import { expandable } from "../ui/expandable";
  // Nodurile fermei: plăci de oțel cu tije, număr de tije necesar pe fiecare bară, lunecarea.
  import FastenerForm from "../joints/FastenerForm.svelte";
  import JointReportView from "../joints/JointReportView.svelte";
  import JointSketch from "../joints/JointSketch.svelte";
  import { fmtNum, pct, utilClass, type TrussJoints, type TrussNodeGroup, type TrussNodeKind } from "../types";

  let { joints = $bindable(), groups, selected = $bindable() }: { joints: TrussJoints; groups: TrussNodeGroup[]; selected: number | null } = $props();
  const cur = $derived(selected !== null ? groups[selected] : null);
  function setKind(kind: TrussNodeKind["kind"]) {
    const t = joints.node.plate_t;
    joints.node = { kind, plate_t: kind === "nailed_plates" ? Math.min(t, 3) : Math.max(t, 6) };
  }
  const total = $derived(groups.reduce((a, g) => a + g.fasteners, 0));
  const failing = $derived(groups.filter((g) => !g.ok || g.utilization > 1 + 1e-9).length);
</script>

<div class="form-stack">
  <fieldset>
    <legend>Alcătuirea nodurilor</legend>
    <div class="grid">
      <label class="inline"><input type="checkbox" bind:checked={joints.enabled} /> Calculează nodurile</label>
      <label><span>Tip</span>
        <select value={joints.node.kind} onchange={(e) => setKind(e.currentTarget.value as TrussNodeKind["kind"])}>
          <option value="nailed_plates">Plăci de oțel pe ambele fețe, cuie / șuruburi</option>
          <option value="bolted_plates">Plăci de oțel pe ambele fețe, buloane / dorni</option>
        </select>
      </label>
      <label><span>Grosimea plăcii [mm]</span><input type="number" step="0.5" min="1" bind:value={joints.node.plate_t} /></label>
      <label><span>Cel mult tije pe rând</span><input type="number" min="1" max="40" bind:value={joints.max_per_row} /></label>
      <label class="inline"><input type="checkbox" bind:checked={joints.slip} /> Lunecarea în îmbinări (K<sub>ser</sub>) în săgeată</label>
      <label class="inline"><input type="checkbox" bind:checked={joints.seismic} /> Îmbinări disipative (NP 005)</label>
    </div>
    <FastenerForm bind:fastener={joints.fastener} kinds={joints.node.kind === "nailed_plates" ? ["nail_ring", "nail_smooth", "screw"] : ["bolt", "dowel"]} />
    <Hint>Fiecare bară care se termină într-un nod are grupul ei de tije, încărcat cu forța axială de la capăt. O talpă continuă prin nod are un singur grup, care preia rezultanta zăbrelelor (înclinată față de fibre). Rândurile încap pe înălțimea barei la distanțele minime EC5 (oțel-lemn), iar numărul de tije pe rând este cel mai mic care trece. La săgeată, fiecare bară primește lunecarea grupurilor de la capete (EC5 Tabel 7.1, × 2 la oțel-lemn).</Hint>
  </fieldset>
</div>

{#if joints.enabled && groups.length}
  <p class="small">{groups.length} grupuri · {total} tije în total{failing ? "" : " · toate trec"}{#if failing} · <span class="bad">{failing} nu trec cu cel mult {joints.max_per_row} tije pe rând</span>{/if}</p>
  <table class="input mono small">
    <thead><tr><th>Nod · bară</th><th>F<sub>d</sub> max [kN]</th><th>α [°]</th><th>Rânduri × pe rând</th><th>Tije</th><th>a<sub>1</sub> / a<sub>2</sub> / a<sub>3</sub> [mm]</th><th>K<sub>ser</sub> [kN/mm]</th><th>Utilizare</th></tr></thead>
    <tbody>
      {#each groups as g, i}
        <tr class:active={i === selected}>
          <td><button class="link" onclick={() => (selected = i)}>{g.label}</button></td>
          <td>{fmtNum(g.force)}</td>
          <td>{fmtNum(g.angle, 0)}</td>
          <td>{g.rows} × {g.per_row}</td>
          <td>{g.fasteners}</td>
          <td>{fmtNum(g.a1, 0)} / {fmtNum(g.a2, 0)} / {fmtNum(g.a3, 0)}</td>
          <td>{fmtNum(g.k_ser, 1)}</td>
          <td class={utilClass(g.ok ? g.utilization : Math.max(g.utilization, 1.01))}>{pct(g.utilization)}</td>
        </tr>
      {/each}
    </tbody>
  </table>
  {#if cur}
    <h3 class="sub">{cur.label}</h3>
    {#if cur.spec}<figure class="panel" use:expandable><JointSketch spec={cur.spec} label={cur.label} /></figure>{/if}
    <JointReportView report={cur.report} maxCases={5} />
  {/if}
{/if}

<style>
  tr.active td { background: #eef4fb; }
  .sub { font-size: 14px; margin: 14px 0 6px; }
</style>
