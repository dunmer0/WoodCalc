<script lang="ts">
  import { plainActions } from "../util";
  import Hint from "../ui/Hint.svelte";
  // Mod „eforturi directe”: eforturi caracteristice pe acțiuni (cu combinații CR 0)
  // sau direct eforturi de calcul pentru o singură clasă de durată.
  import { checkElementWithActions, checkMemberFire, checkMemberForces } from "../api";
  import FireForm from "./FireForm.svelte";
  import FireSummary from "./FireSummary.svelte";
  import ForcesRow from "./ForcesRow.svelte";
  import MemberForm from "./MemberForm.svelte";
  import NmPanel from "./NmPanel.svelte";
  import type { ElementState } from "../project.svelte";
  import { DURATIONS, durationLabel, fireName, fmtNum, pct, utilClass, type FireReport, type Action, type CheckResult, type DesignForces, type ElementReport, type LoadDuration, type MaterialEntry, type NmPoint } from "../types";

  let { el = $bindable(), actions, materials, checks = $bindable(), fireGroup = $bindable(null) }: {
    el: ElementState; actions: Action[]; materials: MaterialEntry[]; checks: CheckResult[];
    /** Verificările la foc, pentru panoul de verificări */
    fireGroup?: { title: string; checks: CheckResult[] } | null;
  } = $props();

  const zero = (): DesignForces => ({ n: 0, m_y: 0, m_z: 0, v_z: 0, v_y: 0, m_x: 0 });
  let perAction = $state(true);
  let forces = $state<DesignForces[]>([]);
  let result = $state<ElementReport | null>(null);
  let error = $state("");
  // eforturile de calcul date direct: la foc se iau η_fi · E_d (SR EN 1995-1-2 2.4.2)
  let fire = $state<{ report: FireReport; minutes: number; combo: string } | null>(null);
  let nm = $state<{ duration: LoadDuration; points: NmPoint[]; pointsZ: NmPoint[]; otherY: number; otherZ: number; note: string } | null>(null);
  $effect(() => {
    while (forces.length < actions.length) forces.push(zero());
    if (forces.length > actions.length) forces.length = actions.length;
  });

  async function run() {
    error = "";
    try {
      const member = $state.snapshot(el.beam.member);
      const fd = el.beam.fire ? $state.snapshot(el.beam.fire) : null;
      fire = null;
      if (perAction) {
        result = await checkElementWithActions(member, plainActions(actions), $state.snapshot(forces), fd);
        if (fd && result.fire) fire = { report: result.fire.report, minutes: fd.minutes, combo: result.fire.combination.name };
        const g = result.governing !== null ? result.results[result.governing] : null;
        checks = g ? g.report.checks : [];
        el.lastUtil = g ? Math.max(g.report.max_utilization, result.fire?.max_utilization ?? 0) : null;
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
        const f = $state.snapshot(el.direct.forces);
        if (fd) {
          const k = el.direct.eta_fi ?? 0.6;
          const ff: DesignForces = { n: f.n * k, m_y: f.m_y * k, m_z: f.m_z * k, v_z: f.v_z * k, v_y: f.v_y * k, m_x: (f.m_x ?? 0) * k };
          fire = { report: await checkMemberFire(member, fd, ff), minutes: fd.minutes, combo: `η_fi = ${fmtNum(k)}` };
        }
        el.lastUtil = Math.max(r.max_utilization, fire?.report.report.max_utilization ?? 0);
        nm = { duration: el.direct.duration, points: [{ n: f.n, m: f.m_y, label: "Eforturi de calcul", main: true }], pointsZ: [{ n: f.n, m: f.m_z, label: "Eforturi de calcul", main: true }], otherY: f.m_z, otherZ: f.m_y, note: "" };
      }
      fireGroup = fire ? { title: `Foc ${fireName(fire)} · ${fire.combo}`, checks: fire.report.report.checks } : null;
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
  <FireForm bind:fire={el.beam.fire} combination={perAction} note={perAction ? "" : "Eforturile la foc se iau η_fi · E_d (2.4.2)."} />
  {#if el.beam.fire && !perAction}
    <label class="narrow" title="SR EN 1995-1-2 2.4.2(3): 0,6 în general, 0,7 la depozite (categoria E)"><span>η<sub>fi</sub></span><input type="number" step="0.05" min="0.1" max="1" value={el.direct.eta_fi ?? 0.6} onchange={(e) => (el.direct.eta_fi = Number(e.currentTarget.value) || 0.6)} /></label>
  {/if}
  {#if fire}<FireSummary report={fire.report} minutes={fire.minutes} combo={fire.combo} util={fire.report.report.max_utilization} />{/if}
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
