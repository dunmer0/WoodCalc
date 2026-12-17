<script lang="ts">
  // Setări: firma și proiectantul (generale, pentru toate proiectele) și datele de identificare ale proiectului.
  import { store } from "./project.svelte";
  import { readLogo, saveSettings, settings } from "./report/settings.svelte";

  let dlg: HTMLDialogElement | undefined = $state();
  let tab: "company" | "project" = $state("project");
  let logoError = $state("");
  const s = $derived(settings.value);
  const info = $derived(store.project.info);

  $effect(() => {
    if (!dlg) return;
    if (store.settingsOpen && !dlg.open) dlg.showModal();
    if (!store.settingsOpen && dlg.open) dlg.close();
  });
  $effect(() => {
    JSON.stringify(settings.value);
    saveSettings();
  });

  async function onLogo(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    if (!f) return;
    try {
      settings.value.logo = await readLogo(f);
      logoError = "";
    } catch (err) {
      logoError = String(err);
    }
  }
</script>

<dialog bind:this={dlg} class="settings-dialog" aria-label="Setări" onclose={() => (store.settingsOpen = false)}>
  <header>
    <h2>Setări</h2>
    <button class="small ghost" aria-label="Închide" onclick={() => (store.settingsOpen = false)}>✕</button>
  </header>
  <div role="tablist" class="tabs">
    <button role="tab" aria-selected={tab === "project"} class:active={tab === "project"} onclick={() => (tab = "project")}>Date proiect</button>
    <button role="tab" aria-selected={tab === "company"} class:active={tab === "company"} onclick={() => (tab = "company")}>Firmă și proiectant</button>
  </div>

  {#if tab === "project"}
    <p class="hint">Se salvează cu proiectul și apar pe coperta și în antetul breviarului.</p>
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
  {:else}
    <p class="hint">Setări generale: rămân aceleași pentru toate proiectele de pe acest calculator.</p>
    <div class="grid two">
      <label class="wide"><span>Firma</span><input bind:value={s.company} /></label>
      <label class="wide"><span>Adresa</span><input bind:value={s.address} /></label>
      <label><span>CUI / Nr. Reg. Com.</span><input bind:value={s.registration} /></label>
      <label><span>Telefon / e-mail</span><input bind:value={s.contact} /></label>
      <label><span>Titlu</span><input bind:value={s.engineer_title} placeholder="ing." /></label>
      <label><span>Proiectant (întocmit)</span><input bind:value={s.engineer} /></label>
      <label><span>Calitatea / atestat</span><input bind:value={s.engineer_role} /></label>
      <label><span>Verificat (opțional)</span><input bind:value={s.checker} /></label>
    </div>
    <div class="logo-row">
      <div class="logo-box">
        {#if s.logo}<img src={s.logo} alt="Logo firmă" />{:else}<span class="muted small">fără logo</span>{/if}
      </div>
      <label><span>Logo (PNG, JPG sau SVG)</span><input type="file" accept="image/png,image/jpeg,image/svg+xml" onchange={onLogo} /></label>
      {#if s.logo}<button class="small" onclick={() => (settings.value.logo = "")}>Șterge logo</button>{/if}
      {#if logoError}<span class="bad small">{logoError}</span>{/if}
    </div>
  {/if}
</dialog>

<style>
  .settings-dialog { border: 1px solid var(--line, #ddd); border-radius: 10px; padding: 18px 22px; width: min(720px, 92vw); max-height: 90vh; overflow: auto; }
  .settings-dialog::backdrop { background: rgb(0 0 0 / 0.25); }
  .settings-dialog header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px; }
  .settings-dialog h2 { margin: 0; font-size: 18px; }
  .grid.two { grid-template-columns: 1fr 1fr; }
  .wide { grid-column: 1 / -1; }
  .logo-row { display: flex; align-items: center; gap: 16px; margin-top: 12px; flex-wrap: wrap; }
  .logo-box { width: 160px; height: 80px; border: 1px dashed var(--line); border-radius: 8px; display: grid; place-items: center; background: #fff; }
  .logo-box img { max-width: 150px; max-height: 70px; }
</style>
