<script lang="ts">
  // Secțiune care se strânge, din panoul de proprietăți; ține minte dacă a fost deschisă.
  import type { Snippet } from "svelte";
  import { saveUi, ui } from "../ui.svelte";

  let { id, title, note = "", open = true, children }: { id: string; title: string; note?: string; /** Starea de la început */ open?: boolean; children: Snippet } = $props();
  const is = $derived(ui.sections[id] ?? open);
</script>

<details class="sec" id="sec-{id}" open={is} ontoggle={(e) => { const v = e.currentTarget.open; if (v !== is) { ui.sections[id] = v; saveUi(); } }}>
  <summary>{title}{#if note}<span class="muted">{note}</span>{/if}</summary>
  {#if is}<div class="in">{@render children()}</div>{/if}
</details>

<style>
  .sec { border-top: 1px solid var(--line); margin: 0 -14px; padding: 0 14px; }
  summary { padding: 9px 0; font-size: 13px; font-weight: 600; cursor: pointer; }
  summary span { font-weight: 400; margin-left: 8px; }
  .in { display: flex; flex-direction: column; gap: 8px; padding-bottom: 12px; }
</style>
