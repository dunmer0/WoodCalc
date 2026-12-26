<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  // Setări generale (aceleași pentru toate proiectele): firma și proiectantul, versiunea aplicației.
  import Modal from "../ui/Modal.svelte";
  import { store } from "../project.svelte";
  import { readLogo, saveSettings, settings } from "../report/settings.svelte";
  import { checkForUpdate, updateState } from "./updater.svelte";

  let tab: "company" | "app" = $state("company");
  let logoError = $state("");
  const s = $derived(settings.value);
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

<Modal bind:open={store.settingsOpen} title="Setări" width={720}>
  <div role="tablist" class="tabs">
    <button role="tab" aria-selected={tab === "company"} class:active={tab === "company"} onclick={() => (tab = "company")}>Firmă și proiectant</button>
    <button role="tab" aria-selected={tab === "app"} class:active={tab === "app"} onclick={() => (tab = "app")}>Aplicație</button>
  </div>

  {#if tab === "app"}
    <p>Versiunea instalată: <strong>{updateState.current ? `v${updateState.current}` : "—"}</strong></p>
    <button class="outline" disabled={updateState.checking} onclick={() => checkForUpdate(true)}>{updateState.checking ? "se caută…" : "Caută actualizări"}</button>
    {#if updateState.message}<p role="status" class="muted small">{updateState.message}</p>{/if}
    <Hint>Datele proiectului (nume, beneficiar, amplasament) sunt în „Date proiect” → Identificare.</Hint>
  {:else}
    <Hint>Setări generale: rămân aceleași pentru toate proiectele de pe acest calculator.</Hint>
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
</Modal>

<style>
  .grid.two { grid-template-columns: 1fr 1fr; }
  .wide { grid-column: 1 / -1; }
  .logo-row { display: flex; align-items: center; gap: 16px; margin-top: 12px; flex-wrap: wrap; }
  .logo-box { width: 160px; height: 80px; border: 1px dashed var(--line); border-radius: 8px; display: grid; place-items: center; background: #fff; }
  .logo-box img { max-width: 150px; max-height: 70px; }
</style>
