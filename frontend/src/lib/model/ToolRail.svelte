<script lang="ts">
  // Bara de pictograme din stânga modelului: selecția, grupurile de comenzi (se deschid lateral) și măsurarea.
  import { command, GROUPS, RAIL_END, RAIL_TOP, type Group } from "./commands";
  import Icon from "./Icon.svelte";
  import { tip } from "./tip";

  let { active, disabled, badges = {}, onrun }: {
    /** Comenzile pornite: unealta curentă și panourile deschise */
    active: Set<string>;
    /** De ce nu se poate folosi o comandă acum; null = se poate */
    disabled: (id: string) => string | null;
    /** Numărul de pe pictograma unei comenzi (de ex. observațiile verificării) */
    badges?: Record<string, { text: string; bad?: boolean } | undefined>;
    onrun: (id: string) => void;
  } = $props();

  let open = $state<string | null>(null);
  let top = $state(0);
  let nav: HTMLElement;
  let fly = $state<HTMLElement | null>(null);

  /** Pictograma grupului: a uneltei pornite din el, altfel a grupului */
  const current = (g: Group) => g.ids.find((id) => active.has(id) && command(id).tool);
  function toggle(g: Group, e: MouseEvent) {
    if (open === g.id) { open = null; return; }
    open = g.id;
    top = (e.currentTarget as HTMLElement).offsetTop;
  }
  // un grup deschis jos urcă atât cât să încapă
  $effect(() => {
    if (!open || !fly) return;
    const max = nav.clientHeight - fly.offsetHeight - 6;
    if (top > max) top = Math.max(6, max);
  });
  function run(id: string, e: MouseEvent) {
    open = null;
    // focusul rămas pe buton ar lua tasta Spațiu
    if (e.detail) (document.activeElement as HTMLElement | null)?.blur?.();
    onrun(id);
  }
  function outside(e: PointerEvent) { if (open && !nav.contains(e.target as Node)) open = null; }
  export function close(): boolean { const was = open !== null; open = null; return was; }
</script>

<svelte:window onpointerdown={outside} />

{#snippet one(id: string)}
  {@const c = command(id)}
  {@const no = disabled(id)}
  <button class="bare ib" class:on={active.has(id)} aria-pressed={active.has(id)} aria-label={c.label} aria-disabled={!!no} use:tip={{ label: c.label, key: c.key, hint: no ?? c.hint, side: "right" }} onclick={(e) => { if (!no) run(id, e); }}><Icon name={c.icon} size={22} /></button>
{/snippet}

<nav class="rail" aria-label="Uneltele modelului" bind:this={nav}>
  {#each RAIL_TOP as id}{@render one(id)}{/each}
  <hr />
  {#each GROUPS as g (g.id)}
    {@const cur = current(g)}
    {@const badge = g.ids.map((id) => badges[id]).find((b) => b?.bad)}
    <button class="bare ib group" class:on={!!cur} class:open={open === g.id} aria-label={g.label} aria-haspopup="menu" aria-expanded={open === g.id}
      use:tip={open ? null : { label: g.label, hint: g.ids.map((id) => command(id).label).join(", "), side: "right" }} onclick={(e) => toggle(g, e)}>
      <Icon name={cur ? command(cur).icon : g.icon} size={22} />
      {#if badge}<span class="dot"></span>{/if}
    </button>
  {/each}
  <hr />
  {#each RAIL_END as id}{@render one(id)}{/each}

  {#if open}
    {@const g = GROUPS.find((x) => x.id === open)!}
    <div class="fly" role="menu" aria-label={g.label} style:top="{top}px" bind:this={fly}>
      <div class="ttl">{g.label}</div>
      {#each g.ids as id}
        {@const c = command(id)}
        {@const no = disabled(id)}
        <button role="menuitem" class="bare row" class:on={active.has(id)} aria-disabled={!!no} use:tip={{ label: c.label, key: c.key, hint: no ?? c.hint, side: "right" }} onclick={(e) => { if (!no) run(id, e); }}>
          <Icon name={c.icon} />
          <span class="nm">{c.label}</span>
          {#if badges[id]}<span class="badge" class:bad={badges[id]!.bad}>{badges[id]!.text}</span>{/if}
          {#if c.key}<kbd>{c.key}</kbd>{/if}
        </button>
      {/each}
    </div>
  {/if}
</nav>

<style>
  .rail { position: relative; z-index: 12; width: 56px; flex: none; background: #fff; border-right: 1px solid var(--line); padding: 5px; display: flex; flex-direction: column; gap: 3px; }
  hr { width: 100%; border: 0; border-top: 1px solid var(--line); margin: 3px 0; flex: none; }
  .ib { position: relative; width: 46px; height: 44px; flex: 0 1 44px; min-height: 30px; border: 0; border-radius: 9px; background: transparent; color: var(--ink); display: flex; align-items: center; justify-content: center; padding: 0; }
  .ib:hover, .row:hover { background: #e9eff6; }
  .ib.open { background: var(--blue-soft); color: var(--blue-dark); }
  .ib.on, .row.on { background: var(--blue); color: #fff; }
  .ib.group::after { content: ""; position: absolute; right: 4px; bottom: 4px; border: 3.5px solid transparent; border-right-color: currentColor; border-bottom-color: currentColor; }
  [aria-disabled="true"] { opacity: .45; cursor: default; }
  .dot { position: absolute; top: 6px; right: 6px; width: 9px; height: 9px; border-radius: 50%; background: #d0453a; border: 1.5px solid #fff; }
  .fly { position: absolute; left: calc(100% + 6px); width: 250px; max-height: 100%; overflow: auto; background: #fff; border: 1px solid var(--line); border-radius: 12px; padding: 7px; box-shadow: 0 12px 34px rgba(20, 40, 60, .2); }
  .ttl { font-size: 12px; font-weight: 600; color: var(--muted); padding: 4px 10px 6px; }
  .row { width: 100%; min-height: 36px; border: 0; background: transparent; color: var(--ink); border-radius: 7px; padding: 0 10px; display: flex; align-items: center; gap: 11px; text-align: left; }
  .nm { flex: 1; }
  kbd { font: 12px "JetBrains Mono", ui-monospace, monospace; opacity: .75; }
  .badge { font-size: 11px; font-weight: 600; padding: 1px 7px; border-radius: 10px; background: #e6ebf1; color: var(--ink); }
  .badge.bad { background: var(--bad); color: #fff; }
</style>
