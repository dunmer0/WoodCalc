<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  // Datele de identificare ale proiectului: coperta și antetul breviarului.
  import { store } from "../project.svelte";
  const info = $derived(store.project.info);
</script>

<Hint>Se salvează cu proiectul și apar pe coperta și în antetul breviarului.</Hint>
<div class="grid two">
  <label><span>Nume scurt (în aplicație și în numele fișierului)</span><input bind:value={store.project.name} /></label>
  <label><span>Număr proiect</span><input bind:value={info.number} placeholder="ex. 24/2026" /></label>
  <label class="wide"><span>Denumirea obiectivului</span><input bind:value={info.title} placeholder="ex. Locuință P+M, șarpantă din lemn" /></label>
  <label class="wide"><span>Beneficiar</span><input bind:value={info.beneficiary} /></label>
  <label class="wide"><span>Amplasament</span><input bind:value={info.location} /></label>
  <label><span>Faza</span>
    <input list="phases" bind:value={info.phase} />
    <datalist id="phases"><option value="SF"></option><option value="DALI"></option><option value="DTAC"></option><option value="PT"></option><option value="DDE"></option><option value="PT + DDE"></option></datalist>
  </label>
  <label><span>Data</span><input type="date" bind:value={info.date} /></label>
  <label class="wide"><span>Partea / specialitatea</span><input bind:value={info.part} /></label>
</div>

<style>
  .grid.two { grid-template-columns: 1fr 1fr; }
  .wide { grid-column: 1 / -1; }
</style>
