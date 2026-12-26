<script lang="ts">
  // Un perete deschis în modelul 3D: piesa aleasă cu verificările ei pe scurt, sau lista verificărilor
  // peretelui, din care se alege piesa. Verificările complete sunt în panoul din dreapta.
  import type { WallAnalysis } from "../types";
  import { fmtNum, pct, utilClass } from "../types";
  import type { WallPiece } from "./wallPieces";
  import { wallRows } from "./wallResults";

  let { pieces, piece, analysis, onselect }: {
    pieces: WallPiece[]; piece: WallPiece | null; analysis: WallAnalysis | null;
    /** Piesa aleasă din listă; null = înapoi la tot peretele */
    onselect: (id: string | null) => void;
  } = $props();

  const rows = $derived(analysis ? wallRows(analysis).filter((r) => r.util > 0).sort((a, b) => b.util - a.util) : []);
  /** Prima piesă verificată de fiecare rând */
  const first = $derived.by(() => {
    const out = new Map<string, string>();
    for (const q of pieces) for (const r of q.rows) if (!out.has(r.key)) out.set(r.key, q.id);
    return out;
  });
</script>

<div class="wp">
  {#if piece}
    {@const p = piece.part}
    <div class="head"><strong>{p.name}</strong>{#if piece.util != null}<span class="mono {utilClass(piece.util)}">{pct(piece.util)}</span>{/if}</div>
    <p class="muted">{p.b}×{p.h} mm{p.material ? ` ${p.material}` : ""} · L = {fmtNum(p.length)} m</p>
    {#if piece.rows.length}
      <ul>{#each piece.rows as r}<li><span>{r.name}</span><span class="mono {utilClass(r.util)}">{pct(r.util)}</span></li>{/each}</ul>
    {:else}
      <p>{piece.note || (analysis ? "Piesa nu are verificare proprie." : "Peretele nu e calculat încă.")}</p>
    {/if}
    <button class="link" onclick={() => onselect(null)}>Toate verificările peretelui</button>
  {:else}
    <p class="muted">Click pe o piesă din desen sau pe un rând, ca să vezi verificarea ei.</p>
    <ul>
      {#each rows as r (r.key)}
        {@const id = first.get(r.key)}
        <li>{#if id}<button class="link" onclick={() => onselect(id)}>{r.name}</button>{:else}<span>{r.name}</span>{/if}<span class="mono {utilClass(r.util)}">{pct(r.util)}</span></li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .wp { display: flex; flex-direction: column; gap: 4px; }
  .head { display: flex; justify-content: space-between; gap: 8px; }
  p { margin: 0; }
  ul { margin: 0; padding: 0; list-style: none; }
  li { display: flex; justify-content: space-between; gap: 8px; padding: 2px 0; border-bottom: 1px solid var(--soft); }
  .link { text-align: left; align-self: flex-start; }
</style>
