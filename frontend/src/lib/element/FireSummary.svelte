<script lang="ts">
  // Un rând cu secțiunea rămasă după carbonizare.
  import { fmtNum, pct, utilClass, type FireReport } from "../types";
  let { report, minutes, combo = "", util }: { report: FireReport; minutes: number; combo?: string; util: number } = $props();
</script>

<p class="hint mono">
  Foc R{fmtNum(minutes, 0)}: β<sub>n</sub> = {fmtNum(report.charring.beta_n, 1)} mm/min · d<sub>char,n</sub> = {fmtNum(report.charring.d_char, 0)} mm · d<sub>ef</sub> = {fmtNum(report.charring.d_ef, 0)} mm
  · secțiunea rămasă {fmtNum(report.b_fi, 0)}×{fmtNum(report.h_fi, 0)} mm · k<sub>fi</sub> = {fmtNum(report.k_fi)}{combo ? ` · ${combo}` : ""} ·
  <strong class={utilClass(util)}>{pct(util)}</strong>
</p>
