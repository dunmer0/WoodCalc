<script lang="ts">
  // Explicație: pe un rând, tăiată, până o deschizi (sau toate deschise din „Explicații complete”).
  import type { Snippet } from "svelte";
  import { ui } from "../ui.svelte";

  let { children }: { children: Snippet } = $props();
  let open = $state(false);
  const full = $derived(ui.hints || open);
</script>

{#if full}
  <p class="hint">
    {@render children()}
    {#if open && !ui.hints}<button class="link small less" onclick={() => (open = false)}>mai puțin</button>{/if}
  </p>
{:else}
  <button class="hint clamped" title="Arată explicația" onclick={() => (open = true)}>
    <span class="i" aria-hidden="true">i</span><span class="txt">{@render children()}</span>
  </button>
{/if}

<style>
  .clamped { display: flex; align-items: center; gap: 6px; width: 100%; border: 0; background: none !important; color: var(--muted) !important; padding: 0 !important; text-align: left; cursor: pointer; min-height: 0 !important; }
  .clamped .txt { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; min-width: 0; flex: 1; }
  .clamped:hover .txt { color: var(--ink); }
  .i { flex: none; display: inline-grid; place-items: center; width: 15px; height: 15px; border: 1px solid #b9b5ae; border-radius: 50%; font-size: 10px; font-weight: 700; font-style: italic; font-family: Georgia, serif; }
  .less { margin-left: 6px; }
</style>
