<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  // Mod „eforturi directe”: eforturi caracteristice pe acțiuni (cu combinații CR 0)
  // sau direct eforturi de calcul pentru o singură clasă de durată.
  import { checkElementWithActions, checkMemberForces } from "../api";
  import ForcesRow from "./ForcesRow.svelte";
  import MemberForm from "./MemberForm.svelte";
  import NmPanel from "./NmPanel.svelte";
  import type { ElementState } from "../project.svelte";
  import { DURATIONS, durationLabel, pct, utilClass, type Action, type CheckResult, type DesignForces, type ElementReport, type LoadDuration, type MaterialEntry, type NmPoint } from "../types";

  let { el = $bindable(), actions, materials, checks = $bindable() }: {
    el: ElementState; actions: Action[]; materials: MaterialEntry[]; checks: CheckResult[];
  } = $props();

  const zero = (): DesignForces => ({ n: 0, m_y: 0, m_z: 0, v_z: 0, v_y: 0, m_x: 0 });
  let perAction = $state(true);
  let forces = $state<DesignForces[]>([]);
  let result = $state<ElementReport | null>(null);
  let error = $state("");
  let nm = $state<{ duration: LoadDuration; points: NmPoint[]; pointsZ: NmPoint[]; otherY: number; otherZ: number; note: string } | null>(null);
  $effect(() => {
    while (forces.length < actions.length) forces.push(zero());
    if (forces.length > actions.length) forces.length = actions.length;
  });

  async function run() {
    error = "";
    try {
      const member = $state.snapshot(el.beam.member);
      if (perAction) {
        result = await checkElementWithActions(member, $state.snapshot(actions).map((a) => ({ ...a, exclusive_group: a.exclusive_group || null })), $state.snapshot(forces));
        const g = result.governing !== null ? result.results[result.governing] : null;
        checks = g ? g.report.checks : [];
        el.lastUtil = g ? g.report.max_utilization : null;
        if (g) {
          const same = result.results.map((r, i) => ({ r, i })).filter(({ r }) => r.combination.duration === g.combination.duration);
          const mk = (ax: "m_y" | "m_z") => same.map(({ r, i }) => ({ n: r.forces.n, m: r.forces[ax], label: r.combination.name, main: i === result!.governing }));
          const others = result.results.length - same.length;
          nm = {
            duration: g.combination.duration, points: mk("m_y"), pointsZ: mk("m_z"), otherY: g.forces.m_z, otherZ: g.forces.m_y,
            note: others ? `Arată combinațiile cu aceeași durată ca cea determinantă (${same.length} din ${result.results.length}).` : "",
          };
        } else nm = null;
      } else {
        const r = await checkMemberForces(member, $state.snapshot(el.direct.forces), el.direct.duration);
        result = null;
        checks = r.checks;
        el.lastUtil = r.max_utilization;
        const f = $state.snapshot(el.direct.forces);
        nm = { duration: el.direct.duration, points: [{ n: f.n, m: f.m_y, label: "Eforturi de calcul", main: true }], pointsZ: [{ n: f.n, m: f.m_z, label: "Eforturi de calcul", main: true }], otherY: f.m_z, otherZ: f.m_y, note: "" };
      }
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="form-stack">
  <MemberForm bind:member={el.beam.member} {materials} />
  <fieldset>
    <legend>Eforturi</legend>
    <div role="radiogroup" aria-label="Tip eforturi" class="segmented small-seg">
      <button role="radio" aria-checked={perAction} class:active={perAction} onclick={() => (perAction = true)}>Caracteristice pe acțiuni</button>
      <button role="radio" aria-checked={!perAction} class:active={!perAction} onclick={() => (perAction = false)}>De calcul (o combinație)</button>
    </div>
    <Hint>N pozitiv = întindere. M în kNm, forțe în kN.</Hint>
    {#if perAction}
      <table class="input">
        <thead><tr><th>Acțiune</th><th>N</th><th>M<sub>y</sub></th><th>M<sub>z</sub></th><th>V<sub>z</sub></th><th>V<sub>y</sub></th><th>T (M<sub>x</sub>)</th></tr></thead>
        <tbody>
          {#each actions as a, i}
            {#if forces[i]}<tr><td>{a.name}</td><ForcesRow bind:forces={forces[i]} /></tr>{/if}
          {/each}
        </tbody>
      </table>
    {:else}
      <label class="narrow"><span>Clasa de durată</span>
        <select bind:value={el.direct.duration}>{#each DURATIONS as d}<option value={d.id}>{d.label}</option>{/each}</select>
      </label>
      <table class="input">
        <thead><tr><th>N</th><th>M<sub>y</sub></th><th>M<sub>z</sub></th><th>V<sub>z</sub></th><th>V<sub>y</sub></th><th>T (M<sub>x</sub>)</th></tr></thead>
        <tbody><tr><ForcesRow bind:forces={el.direct.forces} /></tr></tbody>
      </table>
    {/if}
    <button onclick={run}>Verifică</button>
  </fieldset>
  {#if error}<p class="bad">{error}</p>{/if}
  {#if result}
    <table class="combos">
      <thead><tr><th>Combinație</th><th>Durată</th><th>Utilizare</th></tr></thead>
      <tbody>
        {#each result.results as r, i}
          <tr class:governing={i === result.governing}>
            <td>{r.combination.name}{i === result.governing ? " ★" : ""}</td>
            <td>{durationLabel(r.combination.duration)}</td>
            <td class="mono {utilClass(r.report.max_utilization)}">{pct(r.report.max_utilization)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  {#if nm}
    <NmPanel member={el.beam.member} duration={nm.duration} points={nm.points} pointsZ={nm.pointsZ} otherY={nm.otherY} otherZ={nm.otherZ} note={nm.note} />
  {/if}
</div>
