<script lang="ts">
  // Lista de debitare a unei structuri 3D: bucățile pe secțiuni, cu lungimile reale și unghiurile tăieturilor.
  import { fmtNum } from "../types";
  import Modal from "../ui/Modal.svelte";
  import { downloadCsv } from "../wall/wallBase";
  import { cutList, type StepNotch } from "./cuts";
  import type { StructureSpec } from "./structure3d";

  let { spec, notches = [], open = $bindable() }: { spec: StructureSpec; notches?: StepNotch[]; open: boolean } = $props();

  const cuts = $derived(cutList(spec, notches));
  function cutsCsv() {
    const rows = [["Secțiune", "Bucăți", "Lungime de debitare [m]", "Tăieturi", "Bare"], ...cuts.map((r) => [r.section, String(r.count), fmtNum(r.length), r.angles, r.bars.join(", ")])];
    downloadCsv(`${spec.name} - debitare.csv`, rows.map((r) => r.map((c) => `"${c.replace(/"/g, '""')}"`).join(";")).join("\n"));
  }
</script>

<Modal bind:open title="Listă de debitare" width={900}>
  <p class="muted small">Lungimea de debitare = muchia cea mai lungă a piesei, rotunjită în sus la cm, cu capetele tăiate ca în modelul 3D (coamă în unghi, la fața barei de care se prinde, vertical la streașină). La piesele chertate cu prag, lungimea merge până la vârful ciocului, iar la piesa în care intră sunt trecute locașurile. Fără adaosuri pentru prelucrare.</p>
  <table class="cuts">
    <thead><tr><th>Secțiune</th><th>Buc.</th><th>Lungime [m]</th><th>Tăieturi</th><th>Bare</th></tr></thead>
    <tbody>
      {#each cuts as r}<tr><td>{r.section}</td><td class="mono">{r.count}</td><td class="mono">{fmtNum(r.length)}</td><td>{r.angles}</td><td class="small muted">{r.bars.join(", ")}</td></tr>{/each}
    </tbody>
    <tfoot>
      {#each [...new Set(cuts.map((r) => r.section))] as sec}
        <tr><td>{sec}</td><td class="mono">{cuts.filter((r) => r.section === sec).reduce((a, r) => a + r.count, 0)}</td><td class="mono">Σ {fmtNum(cuts.filter((r) => r.section === sec).reduce((a, r) => a + r.count * r.length, 0))} m</td><td colspan="2"></td></tr>
      {/each}
    </tfoot>
  </table>
  <button class="outline small" onclick={cutsCsv}>Exportă CSV</button>
</Modal>

<style>
  table.cuts { width: 100%; border-collapse: collapse; margin: 0.5rem 0; font-size: 0.85rem; }
  table.cuts th, table.cuts td { border-bottom: 1px solid #e3e7ec; padding: 3px 6px; text-align: left; vertical-align: top; }
  table.cuts tfoot td { font-weight: 600; border-bottom: none; }
</style>
