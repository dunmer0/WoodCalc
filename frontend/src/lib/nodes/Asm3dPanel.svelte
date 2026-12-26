<script lang="ts">
  import CaseSelect from "../ui/CaseSelect.svelte";
  // Rezultatul motorului 3D (plăci shell, lemn FE) pentru un nod din model sau un papuc:
  // vederea WebGL, ipoteza afișată, forțele pe tije și extrasul de plăci.
  import AssemblyDrawing from "./AssemblyDrawing.svelte";
  import AsmForces from "./AsmForces.svelte";
  import type { AssemblyReport, AssemblySpec } from "./assembly";

  let { spec, report, caseIdx = $bindable(null), notes = [] }: { spec: AssemblySpec; report: AssemblyReport; caseIdx?: number | null; notes?: string[] } = $props();
  const shown = $derived(caseIdx ?? report.governing ?? 0);
  const result = $derived(report.cases[shown] ?? null);
</script>

<figure class="panel">
  <figcaption class="muted small">Calculul 3D: plăcile de oțel în element finit shell, lemnul din jurul tijelor în element finit ortotrop. Rotește cu mouse-ul; culorile arată tensiunile în ipoteza afișată.</figcaption>
  <AssemblyDrawing {spec} {report} {result} selected={null} />
  {#if report.cases.length}
    <CaseSelect cases={report.cases} governing={report.governing} bind:value={caseIdx} />
  {/if}
</figure>

{#if result}
  <AsmForces {report} {result} title="Forțele pe tije (3D)" groupHead="Piesa" groupLabel={(g) => spec.members[spec.groups[g]?.member]?.name ?? String(g + 1)} {notes} plasticHint />
{/if}
