<script lang="ts">
  // Diagrama de interacțiune N–M pentru o bară, cu punctele de calcul ale combinațiilor.
  import { nmDiagram } from "../api";
  import NmChart from "./NmChart.svelte";
  import { durationLabel, fmtNum, type LoadDuration, type MemberDesign, type NmAxis, type NmDiagram, type NmPoint } from "../types";

  let { member, duration, points = [], pointsZ = null, trajectory = [], note = "", otherY = 0, otherZ = 0 }: {
    member: MemberDesign; duration: LoadDuration;
    /** punctele pe axa y (M_y) */
    points?: NmPoint[];
    /** punctele pe axa z (M_z); null = fără comutator de axă */
    pointsZ?: NmPoint[] | null;
    trajectory?: { n: number; m: number }[];
    note?: string;
    /** M_z ținut constant pe diagrama lui M_y, și invers [kNm] */
    otherY?: number; otherZ?: number;
  } = $props();

  let axis: NmAxis = $state("y");
  let diagram = $state<NmDiagram | null>(null);
  let error = $state("");
  let last = "";
  $effect(() => {
    const other = axis === "y" ? otherY : otherZ;
    const key = JSON.stringify([member, duration, axis, other]);
    if (key === last) return;
    last = key;
    const m = $state.snapshot(member);
    nmDiagram({ ...m, bearing: null }, duration, axis, Math.abs(other))
      .then((d) => { diagram = d; error = ""; })
      .catch((e) => { diagram = null; error = String(e); });
  });
  const shown = $derived(axis === "y" ? points : (pointsZ ?? []));
</script>

<div class="nm">
  <div class="nm-head">
    <strong>Interacțiune N–M</strong>
    <span class="muted small">clasa de durată {durationLabel(duration).toLowerCase()} (k<sub>mod</sub> al ei)</span>
    {#if pointsZ !== null}
      <span class="segmented small-seg">
        <button class:active={axis === "y"} aria-pressed={axis === "y"} onclick={() => (axis = "y")}>M<sub>y</sub></button>
        <button class:active={axis === "z"} aria-pressed={axis === "z"} onclick={() => (axis = "z")}>M<sub>z</sub></button>
      </span>
    {/if}
  </div>
  {#if error}<p class="bad">{error}</p>{/if}
  {#if diagram}
    <NmChart {diagram} points={shown} trajectory={axis === "y" ? trajectory : []} />
    <p class="muted small">
      N<sub>t,Rd</sub> = {fmtNum(diagram.n_t_rd, 1)} kN · N<sub>c,Rd</sub> = {fmtNum(diagram.n_c_rd, 1)} kN
      · cu flambaj {fmtNum(diagram.n_c_buckling, 1)} kN · M<sub>Rd</sub> = {fmtNum(diagram.m_rd, 2)} kNm.
      Puncte verzi în zona acceptată, roșii în afara ei{trajectory.length > 1 ? "; linia roșie = toate secțiunile combinației afișate" : ""}.
      {#if diagram.other_moment > 1e-9}Curbele țin M<sub>{axis === "y" ? "z" : "y"}</sub> = {fmtNum(diagram.other_moment)} kNm (din combinația determinantă).{:else}Celălalt moment e zero.{/if}
      {note}
    </p>
  {/if}
</div>

<style>
  .nm { margin-top: 12px; }
  .nm-head { display: flex; gap: 12px; align-items: center; flex-wrap: wrap; margin-bottom: 4px; }
</style>
