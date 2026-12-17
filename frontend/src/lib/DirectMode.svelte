<script lang="ts">
  import { checkMemberForces } from "./api";
  import ForcesRow from "./ForcesRow.svelte";
  import ReportView from "./ReportView.svelte";
  import { DURATIONS, type DesignForces, type LoadDuration, type MemberDesign, type MemberReport } from "./types";

  let { member }: { member: MemberDesign } = $props();
  let forces: DesignForces = $state({ n: 0, m_y: 0, m_z: 0, v_z: 0, v_y: 0 });
  let duration: LoadDuration = $state("short_term");
  let report: MemberReport | null = $state(null);
  let error = $state("");

  async function run() {
    error = "";
    try {
      report = await checkMemberForces($state.snapshot(member), $state.snapshot(forces), duration);
    } catch (e) {
      error = String(e);
    }
  }
</script>

<fieldset>
  <legend>Eforturi de calcul (SLU)</legend>
  <p class="hint">N pozitiv = întindere, negativ = compresiune.</p>
  <label class="narrow"><span>Clasa de durată a combinației</span>
    <select bind:value={duration}>
      {#each DURATIONS as d}<option value={d.id}>{d.label}</option>{/each}
    </select>
  </label>
  <table class="input">
    <thead><tr><th>N [kN]</th><th>M<sub>y</sub> [kNm]</th><th>M<sub>z</sub> [kNm]</th><th>V<sub>z</sub> [kN]</th><th>V<sub>y</sub> [kN]</th></tr></thead>
    <tbody><tr><ForcesRow bind:forces /></tr></tbody>
  </table>
  <button onclick={run}>Verifică</button>
</fieldset>

{#if error}<p class="bad">{error}</p>{/if}
{#if report}<ReportView {report} />{/if}
