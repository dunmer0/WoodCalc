<script lang="ts">
  // Uneltele elementului deschis: dimensionare automată, comparație de variante, salvare ca șablon.
  import { store } from "../project.svelte";
  import { copyDesign, designAt, designList, sizingBlocked, type Design } from "./sizing";
  import SizingDialog from "./SizingDialog.svelte";
  import VariantsDialog from "./VariantsDialog.svelte";
  import TemplatesDialog from "./TemplatesDialog.svelte";
  import { templatesUi } from "./userTemplates.svelte";

  /** `short`: butoanele fără puncte de suspensie, pentru panoul îngust din Model 3D */
  let { short = false }: { short?: boolean } = $props();
  const p = $derived(store.project);
  const design = $derived(designAt(p, store.view.kind, store.view.index));
  const no = $derived(design ? sizingBlocked(design) : null);

  let sizing = $state(false);
  let variants = $state(false);
  export function open(what: "sizing" | "variants") { if (what === "sizing") sizing = true; else variants = true; }
  /** De ce nu se poate dimensiona acum; null = se poate */
  export const blocked = () => no;
  // starea de dinaintea ultimei aplicări, pentru anulare
  let undo = $state.raw<{ before: Design; what: string } | null>(null);
  const canUndo = $derived(undo && design && undo.before.state.id === design.state.id);

  function remember(what: string) {
    if (design) undo = { before: copyDesign(design), what };
  }
  function restore() {
    if (!undo || !design) return;
    const list = designList(p, undo.before.kind);
    const i = list.findIndex((x) => x.id === undo!.before.state.id);
    if (i >= 0) list[i] = undo.before.state;
    undo = null;
  }
</script>

{#if design}
  <span class="tools">
    {#if canUndo}
      <button class="link small" onclick={restore}>Anulează {undo!.what}</button>
    {/if}
    <button class="outline small" disabled={!!no} title={no ?? "Alege cea mai mică secțiune care trece sub un prag de utilizare"} onclick={() => (sizing = true)}>Dimensionează{short ? "" : "…"}</button>
    <button class="outline small" disabled={!!no} title={no ?? "Același element cu alt interax, altă secțiune sau altă clasă de lemn, cu m³ și utilizarea alături"} onclick={() => (variants = true)}>Variante{short ? "" : "…"}</button>
    <button class="outline small" title="Păstrează elementul ca punct de pornire, pentru orice proiect" onclick={() => (templatesUi.save = true)}>{short ? "Șablon" : "Salvează ca șablon…"}</button>
  </span>
  {#if sizing}<SizingDialog bind:open={sizing} {design} onapply={() => remember("dimensionarea")} />{/if}
  {#if variants}<VariantsDialog bind:open={variants} {design} onapply={() => remember("varianta aplicată")} />{/if}
{/if}
{#if templatesUi.save}<TemplatesDialog {design} />{/if}

<style>
  .tools { margin-left: auto; display: inline-flex; gap: 6px; align-items: center; flex-wrap: wrap; }
  .tools .outline { min-height: 0; padding: 4px 10px; color: var(--ink); }
</style>
