<script lang="ts">
  // O secțiune numerotată din fila „Date”.
  import type { Snippet } from "svelte";
  let { id, n, title, children }: { id: string; n: number; title: string; children: Snippet } = $props();
</script>

<section {id} class="data-section">
  <h2>{n} · {title}</h2>
  <div class="form-stack">{@render children()}</div>
</section>

<style>
  .data-section { scroll-margin-top: 12px; }
  .data-section h2 { font-size: 15px; margin: 4px 0 10px; }
</style>
