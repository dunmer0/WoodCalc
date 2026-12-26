<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  import { expandable } from "../ui/expandable";
  // Nodurile fermei: plăci de oțel cu tije, număr de tije necesar pe fiecare bară, lunecarea.
  import FastenerForm from "../joints/FastenerForm.svelte";
  import JointReportView from "../joints/JointReportView.svelte";
  import JointSketch from "../joints/JointSketch.svelte";
  import { defaultPunchedPlate, fmtNum, pct, utilClass, type TrussJoints, type TrussNodeGroup, type TrussNodeKind } from "../types";

  let { joints = $bindable(), groups, selected = $bindable() }: { joints: TrussJoints; groups: TrussNodeGroup[]; selected: number | null } = $props();
  const cur = $derived(selected !== null ? groups[selected] : null);
  function setKind(kind: TrussNodeKind["kind"]) {
    if (kind === "punched_plates") {
      joints.node = { kind, plate: defaultPunchedPlate(), max_length: 600 };
      return;
    }
    const t = joints.node.kind === "punched_plates" ? 2 : joints.node.plate_t;
    joints.node = { kind, plate_t: kind === "nailed_plates" ? Math.min(t, 3) : Math.max(t, 6) };
  }
  const punched = $derived(joints.node.kind === "punched_plates");
  const area = $derived(groups.reduce((a, g) => a + 2 * (g.plate ? g.plate.length * g.plate.width : 0), 0) / 1e6);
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
          <option value="punched_plates">Plăci multi-cui presate pe ambele fețe (EC5 8.8)</option>
        </select>
      </label>
      {#if joints.node.kind !== "punched_plates"}
        <label><span>Grosimea plăcii [mm]</span><input type="number" step="0.5" min="1" bind:value={joints.node.plate_t} /></label>
        <label><span>Cel mult tije pe rând</span><input type="number" min="1" max="40" bind:value={joints.max_per_row} /></label>
      {:else}
        <label><span>Lungimea cea mai mare pe o bară [mm]</span><input type="number" step="10" min="40" bind:value={joints.node.max_length} /></label>
      {/if}
      <label class="inline"><input type="checkbox" bind:checked={joints.slip} /> <span>Lunecarea în îmbinări (K<sub>ser</sub>) în săgeată</span></label>
      {#if !punched}<label class="inline"><input type="checkbox" bind:checked={joints.seismic} /> Îmbinări disipative (NP 005)</label>{/if}
    </div>
    {#if joints.node.kind === "punched_plates"}
      {@const pl = joints.node.plate}
      <div class="grid plate">
        <label class="wide"><span>Placa (denumirea producătorului)</span><input bind:value={pl.name} /></label>
        <label><span>Grosime t [mm]</span><input type="number" step="0.1" min="0.5" bind:value={pl.t} /></label>
        <label><span>f<sub>a,0,0,k</sub> [N/mm²]</span><input type="number" step="0.05" min="0" bind:value={pl.f_a00} /></label>
        <label><span>f<sub>a,90,90,k</sub> [N/mm²]</span><input type="number" step="0.05" min="0" bind:value={pl.f_a9090} /></label>
        <label><span>k<sub>1</sub> [N/mm² pe grad]</span><input type="number" step="0.001" bind:value={pl.k1} /></label>
        <label><span>k<sub>2</sub> [N/mm² pe grad]</span><input type="number" step="0.001" bind:value={pl.k2} /></label>
        <label><span>α<sub>0</sub> [°]</span><input type="number" step="1" min="0" max="90" bind:value={pl.alpha0} /></label>
        <label><span>f<sub>t,0,k</sub> [N/mm]</span><input type="number" step="5" min="0" bind:value={pl.f_t0} /></label>
        <label><span>f<sub>c,0,k</sub> [N/mm]</span><input type="number" step="5" min="0" bind:value={pl.f_c0} /></label>
        <label><span>f<sub>v,0,k</sub> [N/mm]</span><input type="number" step="5" min="0" bind:value={pl.f_v0} /></label>
        <label><span>f<sub>t,90,k</sub> [N/mm]</span><input type="number" step="5" min="0" bind:value={pl.f_t90} /></label>
        <label><span>f<sub>c,90,k</sub> [N/mm]</span><input type="number" step="5" min="0" bind:value={pl.f_c90} /></label>
        <label><span>f<sub>v,90,k</sub> [N/mm]</span><input type="number" step="5" min="0" bind:value={pl.f_v90} /></label>
        <label><span>γ<sub>0</sub> [°]</span><input type="number" step="1" bind:value={pl.gamma0} /></label>
        <label><span>k<sub>v</sub></span><input type="number" step="0.05" bind:value={pl.k_v} /></label>
        <label><span>K<sub>ser</sub> pe arie [N/mm³] (0 = fără lunecare)</span><input type="number" step="0.5" min="0" bind:value={pl.k_ser} /></label>
      </div>
      <Hint>Proprietățile plăcii se iau din declarația de performanță a producătorului (EN 14545, încercări EN 1075); valorile puse la început sunt doar orientative și trebuie înlocuite. Pe fiecare bară care se termină în nod se caută cea mai mică lungime de placă (din 10 în 10 mm) la care trec ancorarea (8.8.5.1) și placa pe linia pe care se termină bara (8.8.5.2: de-a curmezișul la înnădiri, în lungul piesei continue la barele care vin înclinat, pe h / sin θ); pe talpa continuă, ancorarea rezultantei zăbrelelor și placa pe linia dintre talpă și zăbrele. Direcția principală a plăcii e în lungul tălpii. Aria efectivă lasă 5 mm la margini și 6·t la capăt. La barele comprimate jumătate din forță trece prin contact (8.8.5.1(3)), deci piesele trebuie tăiate fără rost. γ<sub>M</sub> = 1,25.</Hint>
    {:else}
    <FastenerForm bind:fastener={joints.fastener} kinds={joints.node.kind === "nailed_plates" ? ["nail_ring", "nail_smooth", "screw"] : ["bolt", "dowel"]} />
    <Hint>Fiecare bară care se termină într-un nod are grupul ei de tije, încărcat cu forța axială de la capăt. O talpă continuă prin nod are un singur grup, care preia rezultanta zăbrelelor (înclinată față de fibre). Rândurile încap pe înălțimea barei la distanțele minime EC5 (oțel-lemn), iar numărul de tije pe rând este cel mai mic care trece. La săgeată, fiecare bară primește lunecarea grupurilor de la capete (EC5 Tabel 7.1, × 2 la oțel-lemn). La barele întinse care se termină în nod se verifică și ruperea în bloc a capătului (Anexa A).</Hint>
    {/if}
  </fieldset>
</div>

{#if joints.enabled && groups.length}
  {#if punched}
    <p class="small">{groups.length} capete de bară · {fmtNum(area, 2)} m² de placă în total (ambele fețe){failing ? "" : " · toate trec"}{#if failing} · <span class="bad">{failing} nu trec nici cu lungimea cea mai mare</span>{/if}</p>
  {:else}
    <p class="small">{groups.length} grupuri · {total} tije în total{failing ? "" : " · toate trec"}{#if failing} · <span class="bad">{failing} nu trec cu cel mult {joints.max_per_row} tije pe rând</span>{/if}</p>
  {/if}
  <table class="input mono small">
    <thead><tr><th>Nod · bară</th><th>F<sub>d</sub> max [kN]</th><th>α [°]</th>{#if punched}<th>Placă pe bară [mm]</th><th>A<sub>ef</sub> pe o față [cm²]</th><th>Față de placă [°]</th>{:else}<th>Rânduri × pe rând</th><th>Tije</th><th>a<sub>1</sub> / a<sub>2</sub> / a<sub>3</sub> [mm]</th>{/if}<th>K<sub>ser</sub> [kN/mm]</th><th>Utilizare</th></tr></thead>
    <tbody>
      {#each groups as g, i}
        <tr class:active={i === selected}>
          <td><button class="link" onclick={() => (selected = i)}>{g.label}</button></td>
          <td>{fmtNum(g.force)}</td>
          <td>{fmtNum(g.angle, 0)}</td>
          {#if g.plate}
            <td>{fmtNum(g.plate.length, 0)} × {fmtNum(g.plate.width, 0)}</td>
            <td>{fmtNum(g.plate.a_ef / 100, 0)}</td>
            <td>{fmtNum(g.plate.theta, 0)}</td>
          {:else}
            <td>{g.rows} × {g.per_row}</td>
            <td>{g.fasteners}</td>
            <td>{fmtNum(g.a1, 0)} / {fmtNum(g.a2, 0)} / {fmtNum(g.a3, 0)}</td>
          {/if}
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
  fieldset { min-width: 0; }
  .grid.plate { grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); grid-auto-flow: row; }
  tr.active td { background: #eef4fb; }
  .sub { font-size: 14px; margin: 14px 0 6px; }
</style>
