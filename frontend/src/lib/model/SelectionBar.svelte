<script lang="ts">
  // Acțiunile pentru ce e selectat, plutind deasupra selecției din vederea 3D.
  import type { IconName } from "./icons";
  import Icon from "./Icon.svelte";
  import { tip } from "./tip";

  export type SelAction = { id: string; label: string; icon: IconName; key?: string; hint?: string; danger?: boolean; run: () => void } | "|";
  let { at, actions, minTop = 8 }: {
    /** Mijlocul de sus al selecției, în pixeli față de vedere */
    at: { x: number; y: number };
    actions: SelAction[];
    /** Până unde coboară opțiunile de sus, ca să nu se suprapună */
    minTop?: number;
  } = $props();
  let w = $state(0);
  let vw = $state(0), vh = $state(0);
  const x = $derived(Math.min(Math.max(8, at.x - w / 2), Math.max(8, vw - w - 8)));
  const y = $derived(Math.min(Math.max(minTop, at.y - 66), Math.max(minTop, vh - 100)));
</script>

<div class="area" bind:clientWidth={vw} bind:clientHeight={vh}>
  <div class="bar" role="toolbar" aria-label="Acțiuni pe selecție" bind:offsetWidth={w} style:left="{x}px" style:top="{y}px">
    {#each actions as a}
      {#if a === "|"}<span class="sep"></span>
      {:else}<button class="bare" class:danger={a.danger} aria-label={a.label} use:tip={{ label: a.label, key: a.key, hint: a.hint, side: "top" }} onclick={(e) => { if (e.detail) e.currentTarget.blur(); a.run(); }}><Icon name={a.icon} size={19} /></button>{/if}
    {/each}
  </div>
</div>

<style>
  .area { position: absolute; inset: 0; overflow: hidden; pointer-events: none; z-index: 6; }
  .bar { position: absolute; display: flex; align-items: center; background: #fff; border: 1px solid var(--line); border-radius: 10px; padding: 3px; box-shadow: 0 6px 20px rgba(20, 40, 60, .18); pointer-events: auto; }
  button { width: 34px; height: 34px; border: 0; border-radius: 7px; background: transparent; color: var(--ink); display: flex; align-items: center; justify-content: center; padding: 0; }
  button:hover { background: #e9eff6; }
  button.danger { color: var(--bad); }
  .sep { width: 1px; height: 22px; background: var(--line); margin: 0 3px; }
</style>
