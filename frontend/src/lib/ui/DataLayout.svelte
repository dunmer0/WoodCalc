<script lang="ts">
  // Fila „Date”: cuprins fix în stânga (aceeași ordine la toate elementele), secțiunile în dreapta.
  import type { Snippet } from "svelte";
  import { saveUi, ui } from "../ui.svelte";

  let { sections, children }: { sections: { id: string; label: string; count?: number | null }[]; children: Snippet } = $props();
  let active = $state("");
  let body: HTMLElement | undefined = $state();

  $effect(() => {
    if (!body) return;
    const ids = sections.map((s) => s.id);
    const obs = new IntersectionObserver(
      (entries) => {
        const vis = entries.filter((e) => e.isIntersecting).sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top);
        if (vis.length) active = vis[0].target.id;
      },
      { rootMargin: "0px 0px -65% 0px" },
    );
    for (const id of ids) {
      const el = document.getElementById(id);
      if (el) obs.observe(el);
    }
    return () => obs.disconnect();
  });

  function go(id: string) {
    document.getElementById(id)?.scrollIntoView({ behavior: "smooth", block: "start" });
    active = id;
  }
  function toggleHints() {
    ui.hints = !ui.hints;
    saveUi();
  }
</script>

<div class="data-layout">
  <nav class="toc" aria-label="Secțiuni">
    {#each sections as s, i}
      <button class="toc-item" class:active={(active || sections[0]?.id) === s.id} onclick={() => go(s.id)}>
        {i + 1} · {s.label}{#if s.count}<span class="muted">{" "}({s.count})</span>{/if}
      </button>
    {/each}
    <button class="link small hints" onclick={toggleHints}>{ui.hints ? "Explicații scurte" : "Explicații complete"}</button>
  </nav>
  <div class="data-body form-stack" bind:this={body}>
    {@render children()}
  </div>
</div>

<style>
  .data-layout { display: flex; flex-wrap: wrap; gap: 20px; align-items: flex-start; }
  .toc { flex: 0 0 170px; position: sticky; top: 12px; z-index: 3; background: #fff; display: flex; flex-direction: column; gap: 2px; font-size: 13px; }
  .toc-item { border: 0; background: none !important; color: var(--ink) !important; text-align: left; padding: 7px 10px !important; border-radius: 6px; min-height: 0 !important; }
  .toc-item:hover { background: #eef2f6 !important; }
  .toc-item.active { background: var(--blue-soft) !important; color: var(--blue-dark) !important; font-weight: 600; }
  .hints { margin-top: 10px; text-align: left; padding-left: 10px; background: none !important; }
  .data-body { flex: 999 1 380px; min-width: 0; }
  @media (max-width: 1100px) { .toc { position: static; flex-basis: 100%; flex-direction: row; flex-wrap: wrap; } }
</style>
