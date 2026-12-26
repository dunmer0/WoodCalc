<script lang="ts">
  // Salvarea elementului deschis ca șablon și lista șabloanelor salvate.
  import { untrack } from "svelte";
  import Modal from "../ui/Modal.svelte";
  import { store } from "../project.svelte";
  import { designName, type Design } from "./sizing";
  import { exportTemplates, hasLinks, importTemplates, insertTemplate, KIND_LABEL, removeTemplate, saveTemplate, storeTemplates, templates, templatesUi } from "./userTemplates.svelte";

  let { design }: { design: Design | null } = $props();
  let name = $state(untrack(() => (design ? designName(design) : "")));
  let error = $state("");
  let note = $state("");
  let file: HTMLInputElement | undefined = $state();

  function save() {
    if (!design || !name.trim()) return;
    if (!saveTemplate(store.project, design, name.trim())) { error = "Nu mai e loc pentru șabloane pe acest calculator."; return; }
    templatesUi.save = false;
  }
  async function load(f: File | undefined) {
    if (!f) return;
    error = note = "";
    try { const n = await importTemplates(f); note = n === 1 ? "Un șablon adăugat." : `${n} șabloane adăugate.`; } catch (e) { error = e instanceof Error ? e.message : String(e); }
    if (file) file.value = "";
  }
</script>

{#if templatesUi.save && design}
  <Modal bind:open={templatesUi.save} title="Salvează ca șablon" width={520}>
    <form onsubmit={(e) => { e.preventDefault(); save(); }}>
      <label><span>Numele șablonului</span><input bind:value={name} /></label>
      <p class="muted small">Se păstrează pe acest calculator și apare în meniul „+” al categoriei lui, în orice proiect. Intră geometria, secțiunile și încărcările; zăpada și vântul se iau din proiectul în care îl pui.</p>
      {#if hasLinks(design)}<p class="warn small">Legăturile cu alte elemente din proiect (șarpante, planșee, pereți) nu intră în șablon.</p>{/if}
      {#if error}<p class="bad" role="alert">{error}</p>{/if}
      <div class="actions">
        <button type="button" class="link small left" onclick={() => { templatesUi.save = false; templatesUi.manage = true; }}>Șabloanele tale ({templates.list.length})</button>
        <button type="button" class="outline" onclick={() => (templatesUi.save = false)}>Renunță</button>
        <button type="submit" class="dark" disabled={!name.trim()}>Salvează</button>
      </div>
    </form>
  </Modal>
{:else if templatesUi.manage}
  <Modal bind:open={templatesUi.manage} title="Șabloanele tale" width={620}>
    {#each templates.list as t (t.id)}
      <div class="item">
        <input aria-label="Numele șablonului {t.name}" bind:value={t.name} onchange={storeTemplates} />
        <span class="muted small">{KIND_LABEL[t.kind]}</span>
        <button class="outline small" onclick={() => { insertTemplate(t); templatesUi.manage = false; }}>Pune în proiect</button>
        <button class="small ghost" aria-label="Șterge șablonul {t.name}" onclick={() => { if (confirm(`Ștergi șablonul „${t.name}”?`)) removeTemplate(t.id); }}>✕</button>
      </div>
    {:else}
      <p class="muted">Niciun șablon salvat. Deschide un element și alege „Salvează ca șablon…”.</p>
    {/each}
    {#if error}<p class="bad" role="alert">{error}</p>{/if}
    {#if note}<p class="ok">{note}</p>{/if}
    <div class="actions">
      <input class="hidden" type="file" accept=".json" bind:this={file} onchange={(e) => load(e.currentTarget.files?.[0])} />
      <button class="outline" onclick={() => file?.click()}>Importă din fișier…</button>
      <button class="outline" disabled={!templates.list.length} onclick={() => exportTemplates(templates.list)}>Exportă în fișier</button>
    </div>
  </Modal>
{/if}

<style>
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; align-items: center; }
  .left { margin-right: auto; }
  .item { display: grid; grid-template-columns: 1fr 120px auto auto; gap: 8px; align-items: center; padding: 4px 0; border-bottom: 1px solid var(--soft); }
  .hidden { display: none; }
  form input { width: 100%; box-sizing: border-box; }
</style>
