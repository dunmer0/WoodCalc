<script lang="ts">
  import Resizer from "../ui/Resizer.svelte";
  import { fmtNum, pct, utilClass, type CheckResult } from "../types";

  let { groups, embedded = false, title = "Verificări EC5" }: { groups: { title: string; checks: CheckResult[] }[]; /** Doar lista, într-un alt panou */ embedded?: boolean; title?: string } = $props();
  const all = $derived(groups.flatMap((g) => g.checks));
  const failing = $derived(all.filter((c) => c.utilization > 1 + 1e-9).length);
  const important = (c: CheckResult) => c.values.slice(0, 3);
  const short = (v: number) => (Math.abs(v) >= 1000 ? fmtNum(v, 0) : fmtNum(v, Math.abs(v) < 10 ? 3 : 2));
</script>

{#snippet list()}
  {#each groups as g}
    {#if g.checks.length}
      <div class="group-title">{g.title}</div>
      {#each g.checks as c}
        <div class="card u-{utilClass(c.utilization)}">
          <div class="card-head"><span>{c.title}</span><strong class="mono">{pct(c.utilization)}</strong></div>
          <div class="track"><div style="width:{Math.min(c.utilization, 1) * 100}%"></div></div>
          <div class="mono small muted">
            {c.reference} · {#each important(c) as v, i}{i ? " · " : ""}{v.symbol} {short(v.value)}{v.unit === "-" ? "" : ` ${v.unit}`}{/each}
          </div>
        </div>
      {/each}
    {/if}
  {:else}
    <p class="muted">Nicio verificare încă.</p>
  {/each}
{/snippet}

{#if embedded}{@render list()}
{:else}
<aside aria-label="Verificări" class="checks">
  <Resizer pane="checksW" label="Lățimea panoului de verificări" />
  <div class="checks-head">
    <h2>{title}</h2>
    {#if all.length}
      {#if failing}<span class="pill bad">{failing} nu {failing === 1 ? "trece" : "trec"}</span>{:else}<span class="pill ok">toate trec</span>{/if}
    {/if}
  </div>
  {@render list()}
  <div class="legend">Verde sub 90% · galben 90–100% · roșu peste 100%</div>
</aside>
{/if}
