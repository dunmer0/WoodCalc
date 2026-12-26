<script lang="ts">
  // Meniul „Fișier”: proiect nou, deschidere, fișiere recente, salvare, copii de siguranță și
  // recalculul manual. În browser (fără fereastra aplicației) fișierul se alege și se descarcă.
  import { lastProjectName } from "../project.svelte";
  import { baseName, desktop, dirName, file, forgetRecent, guardUnsaved, openBrowserFile, openProjectFile, openRecentFile, recentFiles, reopenLastProject, saveProject, saveProjectAs, startNewProject, type RecentFile } from "./files.svelte";
  import BackupsDialog from "./BackupsDialog.svelte";

  let { onrecalc }: { onrecalc: () => void } = $props();
  let open = $state(false);
  let fileInput: HTMLInputElement | undefined = $state();
  let backupsOpen = $state(false);

  async function onImport(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const f = input.files?.[0];
    input.value = "";
    if (f && (await guardUnsaved())) await openBrowserFile(f);
  }
  const run = (fn: () => void) => () => { open = false; fn(); };
  // citite la deschiderea meniului
  let last = $state<string | null>(null);
  let recent = $state<RecentFile[]>([]);
  async function toggle() {
    open = !open;
    if (!open) return;
    if (desktop) recent = (await recentFiles()).slice(0, 8);
    else last = lastProjectName();
  }
  async function forget(f: RecentFile) {
    await forgetRecent(f.path);
    recent = recent.filter((r) => r.path !== f.path);
  }
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape") open = false; }} />

<div class="file-menu">
  <button class="outline" aria-haspopup="menu" aria-expanded={open} onclick={toggle}>Fișier ▾</button>
  {#if open}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="menu-back" onpointerdown={() => (open = false)}></div>
    <div class="menu" role="menu" aria-label="Fișier">
      <button role="menuitem" onclick={run(startNewProject)}>Proiect nou{#if desktop}<kbd>Ctrl+N</kbd>{/if}</button>
      {#if desktop}
        <button role="menuitem" onclick={run(openProjectFile)}>Deschide…<kbd>Ctrl+O</kbd></button>
      {:else}
        <button role="menuitem" onclick={run(() => fileInput?.click())}>Deschide proiect…</button>
        {#if last}<button role="menuitem" onclick={run(reopenLastProject)}>Redeschide ultimul proiect („{last}”)</button>{/if}
      {/if}
      <button role="menuitem" onclick={run(saveProject)}>{desktop ? "Salvează" : "Salvează proiect (.woodcalc.json)"}<kbd>Ctrl+S</kbd></button>
      {#if desktop}
        <button role="menuitem" onclick={run(saveProjectAs)}>Salvează ca…<kbd>Ctrl+Shift+S</kbd></button>
        <hr />
        <p class="head">Fișiere recente</p>
        {#each recent as f (f.path)}
          <div class="recent" class:missing={f.missing}>
            <button role="menuitem" disabled={f.missing} title={f.path} onclick={run(() => openRecentFile(f.path))}>
              <span class="name">{baseName(f.path).replace(/\.woodcalc\.json$/i, "")}</span>
              <span class="where">{f.missing ? "nu mai e la locul lui" : dirName(f.path)}</span>
            </button>
            <button class="x" aria-label="Scoate din listă {baseName(f.path)}" title="Scoate din listă" onclick={() => forget(f)}>✕</button>
          </div>
        {:else}
          <p class="none">Încă niciunul. Apar aici proiectele deschise sau salvate.</p>
        {/each}
        <hr />
        <button role="menuitem" onclick={run(() => (backupsOpen = true))}>Copii de siguranță…</button>
      {/if}
      <hr />
      <button role="menuitem" onclick={run(onrecalc)}>Recalculează</button>
    </div>
  {/if}
  <input bind:this={fileInput} type="file" accept=".json" hidden onchange={onImport} />
</div>

{#if desktop}<BackupsDialog bind:open={backupsOpen} />{/if}

<style>
  .file-menu { position: relative; }
  .menu-back { position: fixed; inset: 0; z-index: 29; }
  .menu { position: absolute; z-index: 30; top: calc(100% + 4px); left: 0; width: 340px; max-height: 80vh; overflow-y: auto; background: #fff; border: 1px solid var(--line, #d6d3ce); border-radius: 10px; box-shadow: 0 8px 24px rgb(0 0 0 / 0.12); padding: 6px; display: flex; flex-direction: column; }
  .menu button { border: 0; background: none !important; color: var(--ink) !important; text-align: left; padding: 8px 10px; border-radius: 6px; font-size: 13px; display: flex; justify-content: space-between; align-items: center; gap: 12px; }
  .menu button:hover:not(:disabled), .menu button:focus-visible { background: #f1ede7 !important; }
  .menu hr { border: 0; border-top: 1px solid var(--line, #eee); margin: 4px 0; width: 100%; }
  kbd { font: 11px Inter, "Segoe UI", sans-serif; color: var(--muted); }
  .head { margin: 4px 10px 2px; font-size: 11px; font-weight: 600; text-transform: uppercase; letter-spacing: .05em; color: var(--muted); }
  .none { margin: 2px 10px 6px; font-size: 12px; color: var(--muted); }
  .recent { display: flex; align-items: stretch; }
  .recent > button:first-child { flex: 1; min-width: 0; flex-direction: column; align-items: flex-start; gap: 1px; padding: 6px 10px; }
  .recent .name { font-weight: 500; }
  .recent .where { font-size: 11px; color: var(--muted); max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .recent.missing .name { color: var(--muted); }
  .recent .x { flex: none; padding: 4px 8px; color: var(--muted) !important; visibility: hidden; }
  .recent:hover .x, .recent .x:focus-visible { visibility: visible; }
</style>
