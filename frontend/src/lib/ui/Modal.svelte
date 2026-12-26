<script lang="ts">
  // Dialog modal comun: ține sincron <dialog> cu `open` (închidere cu ✕, Esc sau din cod).
  import type { Snippet } from "svelte";

  let { open = $bindable(false), title, width = 760, children }: { open: boolean; title: string; width?: number; children: Snippet } = $props();
  let dlg: HTMLDialogElement | undefined = $state();

  $effect(() => {
    if (!dlg) return;
    if (open && !dlg.open) dlg.showModal();
    if (!open && dlg.open) dlg.close();
  });
</script>

<dialog bind:this={dlg} class="modal" style:width="min({width}px, 94vw)" aria-label={title} onclose={() => (open = false)}>
  <header>
    <h2>{title}</h2>
    <button class="small ghost" aria-label="Închide" onclick={() => (open = false)}>✕</button>
  </header>
  {@render children()}
</dialog>

<style>
  .modal { border: 1px solid var(--line, #ddd); border-radius: 10px; padding: 18px 22px; max-height: 90vh; overflow: auto; }
  .modal::backdrop { background: rgb(0 0 0 / 0.25); }
  .modal header { display: flex; justify-content: space-between; align-items: center; margin-bottom: 8px; }
  .modal h2 { margin: 0; font-size: 18px; }
</style>
