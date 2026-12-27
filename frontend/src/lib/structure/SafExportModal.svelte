<script lang="ts">
  // Exportul SAF al unei structuri 3D: modelul de calcul (bare, secțiuni, reazeme, articulații,
  // cazuri, combinații, încărcările de pe bare) ca fișier Excel pentru alte programe de calcul.
  import { seismicSite, store } from "../project.svelte";
  import { download, XLSX_TYPE } from "../ui/download";
  import Modal from "../ui/Modal.svelte";
  import { projectActions, snap } from "../util";
  import { exportSaf, type SafExport, type StructureSpec } from "./structure3d";

  let { spec, open = $bindable() }: { spec: StructureSpec; open: boolean } = $props();

  let exact = $state(false);
  // doar modelul, pentru cine pune încărcările independent în celălalt program
  let modelOnly = $state(false);
  let busy = $state(false);
  let error = $state("");
  let done = $state<{ name: string; out: SafExport } | null>(null);

  async function save() {
    const p = store.project;
    busy = true;
    error = "";
    done = null;
    try {
      const out = await exportSaf(snap(spec), projectActions(p), snap(p.snow), snap(p.wind), seismicSite(p), { project: p.info.title || p.name, number: p.info.number, exact_loads: exact, model_only: modelOnly });
      const name = `${p.name || "Proiect"} - ${spec.name} - SAF${modelOnly ? " model" : ""}.xlsx`;
      download(name, new Uint8Array(out.file), XLSX_TYPE);
      done = { name, out };
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<Modal bind:open title="Export SAF" width={680}>
  <p>SAF este un fișier Excel pe care îl deschid FEM-Design (de la versiunea 21; secțiunile dreptunghiulare de lemn de la 22), SCIA Engineer, AxisVM, RFEM și altele. Se exportă modelul de calcul al structurii „{spec.name}”: nodurile, barele cu secțiunile și articulațiile lor, reazemele, cazurile de încărcare, combinațiile și încărcările așa cum ajung ele pe bare în WoodCalc.</p>
  <p class="muted small">În FEM-Design: File → Import → SAF. Cazurile de încărcare au numele acțiunilor din WoodCalc, deci reacțiunile și eforturile se pot compara caz cu caz.</p>
  <label class="inline check"><input type="checkbox" bind:checked={modelOnly} /> Doar modelul, fără încărcări (pui tu cazurile și încărcările în celălalt program, ca verificare independentă)</label>
  <label class="inline check" class:off={modelOnly}><input type="checkbox" bind:checked={exact} disabled={modelOnly} /> Încărcări exacte, bucată cu bucată (mii de rânduri; importul durează mai mult)</label>
  <div class="row">
    <button class="dark" disabled={busy} onclick={save}>{busy ? "Se scrie…" : "Salvează fișierul SAF"}</button>
  </div>
  {#if error}<p class="note err">{error}</p>{/if}
  {#if done}
    <p class="note">S-a salvat „{done.name}” în dosarul de descărcări: {done.out.nodes} noduri, {done.out.members} bare, {done.out.supports} reazeme, {done.out.hinges} capete cu articulații{#if done.out.cases}, {done.out.cases} cazuri de încărcare, {done.out.combinations} combinații, {done.out.loads} încărcări{:else}, fără încărcări{/if}.</p>
    {#if done.out.notes.length}
      <p><strong>De știut la import</strong></p>
      <ul class="small">{#each done.out.notes as n}<li>{n}</li>{/each}</ul>
    {/if}
  {/if}
</Modal>

<style>
  .check { margin: 0.4rem 0; }
  .off { opacity: 0.5; }
  .row { display: flex; gap: 0.5rem; margin: 0.6rem 0; }
  ul { margin: 0.2rem 0 0; padding-left: 1.1rem; }
  li { margin-bottom: 0.25rem; }
</style>
