<script lang="ts">
  import { checkElementWithActions } from "./api";
  import ForcesRow from "./ForcesRow.svelte";
  import ReportView from "./ReportView.svelte";
  import { ACTION_KINDS, durationLabel, type Action, type DesignForces, type ElementReport, type MemberDesign } from "./types";

  let { member }: { member: MemberDesign } = $props();

  interface Row { action: Action; forces: DesignForces }
  const zero = (): DesignForces => ({ n: 0, m_y: 0, m_z: 0, v_z: 0, v_y: 0 });
  let rows: Row[] = $state([
    { action: { name: "G", kind: "permanent", duration: null, exclusive_group: null }, forces: zero() },
    { action: { name: "S", kind: "snow", duration: null, exclusive_group: null }, forces: zero() },
  ]);
  let result: ElementReport | null = $state(null);
  let selected: number | null = $state(null);
  let error = $state("");

  const add = () => rows.push({ action: { name: `Q${rows.length}`, kind: "wind", duration: null, exclusive_group: null }, forces: zero() });
  const remove = (i: number) => rows.splice(i, 1);

  async function run() {
    error = "";
    try {
      const snap = $state.snapshot(rows).map((r) => ({
        ...r,
        action: { ...r.action, exclusive_group: r.action.exclusive_group || null },
      }));
      result = await checkElementWithActions($state.snapshot(member), snap.map((r) => r.action), snap.map((r) => r.forces));
      selected = result.governing;
    } catch (e) {
      error = String(e);
    }
  }
</script>

<fieldset>
  <legend>Acțiuni și eforturi caracteristice</legend>
  <p class="hint">
    Combinațiile SLU se generează după CR 0-2012 (1,35·G / 1,0·G, 1,5·Q<sub>1</sub>, 1,5·ψ<sub>0</sub>·Q<sub>i</sub>).
    Acțiunile cu același grup se exclud reciproc (ex. vânt presiune / suctiune).
  </p>
  <table class="input">
    <thead>
      <tr>
        <th>Nume</th><th>Tip</th><th>Grup exclusiv</th>
        <th>N [kN]</th><th>M<sub>y</sub> [kNm]</th><th>M<sub>z</sub> [kNm]</th><th>V<sub>z</sub> [kN]</th><th>V<sub>y</sub> [kN]</th><th></th>
      </tr>
    </thead>
    <tbody>
      {#each rows as row, i}
        <tr>
          <td><input class="name" bind:value={row.action.name} /></td>
          <td>
            <select bind:value={row.action.kind}>
              {#each ACTION_KINDS as k}<option value={k.id}>{k.label}</option>{/each}
            </select>
          </td>
          <td><input class="name" bind:value={row.action.exclusive_group} /></td>
          <ForcesRow bind:forces={row.forces} />
          <td><button class="small" onclick={() => remove(i)}>✕</button></td>
        </tr>
      {/each}
    </tbody>
  </table>
  <button class="secondary" onclick={add}>+ Acțiune</button>
  <button onclick={run}>Generează combinații și verifică</button>
</fieldset>

{#if error}<p class="bad">{error}</p>{/if}
{#if result}
  <h3>Combinații SLU ({result.results.length})</h3>
  <table class="combos">
    <thead><tr><th>Combinație</th><th>Durată</th><th>N</th><th>M<sub>y</sub></th><th>V<sub>z</sub></th><th>Utilizare</th></tr></thead>
    <tbody>
      {#each result.results as r, i}
        <tr class:governing={i === result.governing} class:sel={i === selected} onclick={() => (selected = i)}>
          <td>{r.combination.name}{i === result.governing ? " ★" : ""}</td>
          <td>{durationLabel(r.combination.duration)}</td>
          <td>{r.forces.n.toFixed(2)}</td>
          <td>{r.forces.m_y.toFixed(2)}</td>
          <td>{r.forces.v_z.toFixed(2)}</td>
          <td class={r.report.ok ? "ok" : "bad"}>{(r.report.max_utilization * 100).toFixed(1)}%</td>
        </tr>
      {/each}
    </tbody>
  </table>
  {#if selected !== null}
    <h3>Detalii: {result.results[selected].combination.name}</h3>
    <ReportView report={result.results[selected].report} />
  {/if}
{/if}
