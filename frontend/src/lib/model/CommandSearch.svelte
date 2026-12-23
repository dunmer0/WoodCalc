<script lang="ts">
  // Căutarea unei comenzi după nume sau după ce face; Spațiu sau Ctrl+K o deschide, Enter o pornește.
  import { findCommands } from "./commands";
  import Icon from "./Icon.svelte";

  let { disabled, onrun }: { disabled: (id: string) => string | null; onrun: (id: string) => void } = $props();
  let open = $state(false);
  let q = $state("");
  let at = $state(0);
  let input = $state<HTMLInputElement | null>(null);
  let box: HTMLElement;
  const found = $derived(findCommands(q).slice(0, 8));

  export function show() { open = true; q = ""; at = 0; }
  export function close(): boolean { const was = open; open = false; return was; }
  $effect(() => { if (open) input?.focus(); });

  function run(id: string | undefined) {
    if (!id || disabled(id)) return;
    open = false;
    onrun(id);
  }
  function key(e: KeyboardEvent) {
    if (e.key === "ArrowDown") at = Math.min(at + 1, found.length - 1);
    else if (e.key === "ArrowUp") at = Math.max(at - 1, 0);
    else if (e.key === "Enter") run(found[at]?.id);
    else if (e.key === "Escape") open = false;
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<svelte:window onpointerdown={(e) => { if (open && !box.contains(e.target as Node)) open = false; }} />

<div class="search" bind:this={box}>
  {#if open}
    <input bind:this={input} bind:value={q} oninput={() => (at = 0)} onkeydown={key} placeholder="de ex. contrafișe, taie, excel" role="combobox" aria-label="Caută o comandă" aria-expanded="true" aria-controls="cmd-list" aria-activedescendant={found[at] ? `cmd-${found[at].id}` : undefined} />
    <div class="list" id="cmd-list" role="listbox" aria-label="Comenzi">
      {#each found as c, i (c.id)}
        {@const no = disabled(c.id)}
        <button class="bare" id="cmd-{c.id}" role="option" aria-selected={i === at} class:at={i === at} aria-disabled={!!no} tabindex="-1" onpointermove={() => (at = i)} onclick={() => run(c.id)}>
          <span class="ic"><Icon name={c.icon} /></span>
          <span class="tx"><strong>{c.label}</strong><small>{no ?? c.hint}</small></span>
          {#if c.key}<kbd>{c.key}</kbd>{/if}
        </button>
      {:else}<p class="muted small">Nicio comandă găsită.</p>{/each}
    </div>
  {:else}
    <button class="bare ask" onclick={show}><Icon name="search" size={16} /><span>Caută o comandă…</span><kbd>Spațiu</kbd></button>
  {/if}
</div>

<style>
  .search { position: relative; flex: 1 1 200px; max-width: 340px; min-width: 130px; }
  .ask, input { width: 100%; height: 36px; border: 1px solid #c5ccd4; border-radius: 8px; padding: 0 10px; font: inherit; font-size: 13px; }
  .ask { display: flex; align-items: center; gap: 8px; background: var(--panel); color: var(--muted); }
  .ask span { flex: 1; min-width: 0; text-align: left; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  input { border-color: var(--blue); }
  .list { position: absolute; z-index: 60; top: calc(100% + 6px); left: 0; width: max(100%, 420px); background: #fff; border: 1px solid var(--line); border-radius: 12px; padding: 6px; box-shadow: 0 18px 50px rgba(20, 40, 60, .25); }
  .list button { width: 100%; min-height: 44px; display: flex; align-items: center; gap: 12px; padding: 4px 10px; border: 0; border-radius: 8px; background: transparent; color: var(--ink); text-align: left; }
  .list button.at { background: #e9eff6; }
  .list button[aria-disabled="true"] { opacity: .5; }
  .ic { color: var(--blue); }
  .tx { flex: 1; display: flex; flex-direction: column; }
  .tx strong { font-weight: 600; }
  .tx small { font-size: 12px; color: var(--muted); }
  kbd { font: 12px "JetBrains Mono", ui-monospace, monospace; color: var(--muted); }
  p { margin: 6px 10px; }
</style>
