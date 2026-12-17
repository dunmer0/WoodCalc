<script lang="ts">
  // Încărcările definite o singură dată pe proiect (zăpadă CR 1-1-3; vântul urmează).
  import { roofSnow } from "./api";
  import { store } from "./project.svelte";
  import { EXPOSURES, IMPORTANCE_CLASSES, fmtNum, type SnowCaseLoad } from "./types";

  let dlg: HTMLDialogElement | undefined = $state();
  const p = $derived(store.project);
  let a1 = $state(35);
  let a2 = $state(35);
  let cases: SnowCaseLoad[] = $state([]);

  $effect(() => {
    if (!dlg) return;
    if (store.loadsOpen && !dlg.open) dlg.showModal();
    if (!store.loadsOpen && dlg.open) dlg.close();
  });

  $effect(() => {
    if (!store.loadsOpen) return;
    const site = $state.snapshot(p.snow);
    const roof = { type: "duopitch" as const, alpha1_deg: a1 || 0, alpha2_deg: a2 || 0 };
    roofSnow(site, roof).then((c) => (cases = c)).catch(() => (cases = []));
  });
</script>

<dialog bind:this={dlg} class="loads-dialog" aria-label="Încărcări pe proiect" onclose={() => (store.loadsOpen = false)}>
  <header>
    <h2>Încărcări pe proiect</h2>
    <button class="small ghost" aria-label="Închide" onclick={() => (store.loadsOpen = false)}>✕</button>
  </header>

  <fieldset>
    <legend>Zăpadă · CR 1-1-3/2012</legend>
    <p class="hint">
      Se definesc o singură dată și se aplică automat fiecărui element care are bifat „Zăpadă din proiect”,
      cu unghiul α egal cu panta elementului: s = γ<sub>Is</sub>·μ<sub>1</sub>·C<sub>e</sub>·C<sub>t</sub>·s<sub>k</sub>.
    </p>
    <div class="grid">
      <label><span>s<sub>k</sub> pe sol [kN/m²]</span><input type="number" step="0.1" min="0" bind:value={p.snow.s_k} /></label>
      <label><span>Clasă de importanță</span>
        <select bind:value={p.snow.importance}>{#each IMPORTANCE_CLASSES as c}<option value={c.id}>{c.label}</option>{/each}</select>
      </label>
      <label><span>Condiții de expunere</span>
        <select bind:value={p.snow.exposure}>{#each EXPOSURES as c}<option value={c.id}>{c.label}</option>{/each}</select>
      </label>
      <label><span>C<sub>t</sub></span><input type="number" step="0.05" min="0" bind:value={p.snow.c_t} /></label>
      <label class="inline"><input type="checkbox" bind:checked={p.snow.snow_guards} /> Parazăpezi / atic (μ ≥ 0,8)</label>
    </div>

    <h3>Verificare rapidă: acoperiș în două ape</h3>
    <div class="grid">
      <label><span>α<sub>1</sub> apa stângă [°]</span><input type="number" step="1" min="0" max="90" bind:value={a1} /></label>
      <label><span>α<sub>2</sub> apa dreaptă [°]</span><input type="number" step="1" min="0" max="90" bind:value={a2} /></label>
    </div>
    <table class="input">
      <thead><tr><th>Caz</th><th>μ stânga</th><th>s stânga [kN/m²]</th><th>μ dreapta</th><th>s dreapta [kN/m²]</th></tr></thead>
      <tbody>
        {#each cases as c}
          <tr><td>{c.label}</td><td class="mono">{fmtNum(c.mu_left)}</td><td class="mono">{fmtNum(c.s_left)}</td><td class="mono">{fmtNum(c.mu_right)}</td><td class="mono">{fmtNum(c.s_right)}</td></tr>
        {/each}
      </tbody>
    </table>
  </fieldset>

  <fieldset>
    <legend>Vânt · CR 1-1-4/2012</legend>
    <p class="muted small">Urmează: q<sub>b</sub> introdus aici, coeficienții de presiune calculați automat.</p>
  </fieldset>
</dialog>

<style>
  .loads-dialog { border: 1px solid var(--line, #ddd); border-radius: 10px; padding: 18px 22px; width: min(760px, 92vw); }
  .loads-dialog::backdrop { background: rgb(0 0 0 / 0.25); }
  .loads-dialog header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px; }
  .loads-dialog h2 { margin: 0; font-size: 18px; }
  .loads-dialog h3 { font-size: 13px; margin: 14px 0 6px; }
  .loads-dialog fieldset { margin-bottom: 12px; }
</style>
