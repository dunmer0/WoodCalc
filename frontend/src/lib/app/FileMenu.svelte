<script lang="ts">
  // Meniul „Fișier”: deschide / salvează proiectul și recalculul manual.
  import { exportProject, hasContentNow, importProject, lastProjectName, newProject, openLastProject } from "../project.svelte";

  let { onrecalc }: { onrecalc: () => void } = $props();
  let open = $state(false);
  let fileInput: HTMLInputElement | undefined = $state();

  async function onImport(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    if (!f) return;
    try {
      await importProject(f);
    } catch (err) {
      alert(String(err));
    }
  }
  const run = (fn: () => void) => () => { open = false; fn(); };
  /** citit la deschiderea meniului (copia se schimbă doar la pornire) */
  let last = $state<string | null>(null);
  function toggle() {
    open = !open;
    if (open) last = lastProjectName();
  }
  // Proiectul curent se pierde dacă nu e salvat în fișier: cerem confirmarea doar când are ceva în el.
  const confirmDiscard = () => !hasContentNow() || confirm("Proiectul deschis se închide. L-ai salvat în fișier (Fișier → Salvează)?");
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape") open = false; }} />

<div class="file-menu">
  <button class="outline" aria-haspopup="menu" aria-expanded={open} onclick={toggle}>Fișier ▾</button>
  {#if open}
    <div class="menu" role="menu" aria-label="Fișier">
      <button role="menuitem" onclick={run(() => { if (confirmDiscard()) newProject(); })}>Proiect nou</button>
      <button role="menuitem" onclick={run(() => fileInput?.click())}>Deschide proiect…</button>
      {#if last}<button role="menuitem" onclick={run(() => { if (confirmDiscard()) openLastProject(); })}>Redeschide ultimul proiect („{last}”)</button>{/if}
      <button role="menuitem" onclick={run(exportProject)}>Salvează proiect (.woodcalc.json)</button>
      <hr />
      <button role="menuitem" onclick={run(onrecalc)}>Recalculează</button>
    </div>
  {/if}
  <input bind:this={fileInput} type="file" accept=".json" hidden onchange={onImport} />
</div>

<style>
  .file-menu { position: relative; }
  .menu { position: absolute; z-index: 30; top: calc(100% + 4px); left: 0; min-width: 240px; background: #fff; border: 1px solid var(--line, #d6d3ce); border-radius: 10px; box-shadow: 0 8px 24px rgb(0 0 0 / 0.12); padding: 6px; display: flex; flex-direction: column; }
  .menu button { border: 0; background: none !important; color: var(--ink) !important; text-align: left; padding: 8px 10px; border-radius: 6px; font-size: 13px; }
  .menu button:hover, .menu button:focus-visible { background: #f1ede7 !important; }
  .menu hr { border: 0; border-top: 1px solid var(--line, #eee); margin: 4px 0; }
</style>
