<script lang="ts">
  // Bloc pliabil pentru opțiunile rare din „Opțiuni de calcul”.
  import type { Snippet } from "svelte";
  let { title, note = "", open = false, children }: { title: string; note?: string; open?: boolean; children: Snippet } = $props();
  // svelte-ignore state_referenced_locally
  let isOpen = $state(open);
</script>

<div class="fold" class:open={isOpen}>
  <button class="fold-head" aria-expanded={isOpen} onclick={() => (isOpen = !isOpen)}>
    <span><span aria-hidden="true">{isOpen ? "▾" : "▸"}</span> {title}</span>
    {#if note}<span class="muted small">{note}</span>{/if}
  </button>
  {#if isOpen}<div class="fold-body form-stack">{@render children()}</div>{/if}
</div>

<style>
  .fold { border: 1px solid var(--soft, #e4e1dc); border-radius: 10px; background: #fff; }
  .fold-head { display: flex; justify-content: space-between; gap: 12px; width: 100%; border: 0; background: none !important; color: var(--ink) !important; padding: 10px 14px !important; text-align: left; font-weight: 600; min-height: 0 !important; }
  .fold-body { padding: 0 12px 12px; }
</style>
