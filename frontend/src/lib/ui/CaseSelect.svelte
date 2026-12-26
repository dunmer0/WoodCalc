<script lang="ts">
  // Alegerea ipotezei afișate: cea determinantă (implicit) sau una anume din listă.
  import { pct } from "../types";

  let { cases, governing, value = $bindable(null) }: { cases: { name: string; utilization: number }[]; governing: number | null; value?: number | null } = $props();
</script>

<div class="grid">
  <label><span>Ipoteza afișată</span>
    <select value={value ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); value = v < 0 ? null : v; }}>
      <option value={-1}>Determinantă ({governing !== null ? cases[governing].name : "—"})</option>
      {#each cases as c, i}<option value={i}>{c.name} · {pct(c.utilization)}</option>{/each}
    </select>
  </label>
</div>
