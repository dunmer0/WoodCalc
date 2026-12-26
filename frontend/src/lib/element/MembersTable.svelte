<script lang="ts">
  // Piesele unui element: un rând pe piesă (material, secțiune, clasă, utilizare); rândul deschis arată formularul complet.
  import MemberForm from "./MemberForm.svelte";
  import { pct, utilClass, type MaterialEntry, type MemberDesign } from "../types";

  export type MemberRow = {
    key: string;
    label: string;
    member: MemberDesign;
    util?: number | null;
    stability?: boolean;
    bearing?: boolean;
    autoStability?: string;
    /** text scurt după nume (ex. „b = lățimea pe zid”) */
    note?: string;
  };
  let { rows, materials }: { rows: MemberRow[]; materials: MaterialEntry[] } = $props();
  let open: Record<string, boolean> = $state({});
  const hasUtil = $derived(rows.some((r) => r.util !== undefined));
  const matName = (id: string) => materials.find((m) => m.id === id)?.name ?? id;
</script>

<div class="members">
  <table>
    <thead><tr><th>Piesă</th><th>Material</th><th>b × h [mm]</th><th>Cls.</th>{#if hasUtil}<th>Utilizare</th>{/if}<th></th></tr></thead>
    <tbody>
      {#each rows as r (r.key)}
        <tr class:open={open[r.key]}>
          <td><button class="link name" onclick={() => (open[r.key] = !open[r.key])}>{r.label}</button>{#if r.note}<span class="muted small">{" · "}{r.note}</span>{/if}</td>
          <td>{matName(r.member.material)}</td>
          <td class="mono">{r.member.section.b} × {r.member.section.h}</td>
          <td>{r.member.service_class.slice(2)}</td>
          {#if hasUtil}<td class="mono {r.util != null ? utilClass(r.util) : ''}">{r.util != null ? pct(r.util) : "—"}</td>{/if}
          <td><button class="small ghost" aria-expanded={!!open[r.key]} aria-label="{open[r.key] ? 'Ascunde' : 'Arată'} detaliile pentru {r.label}" onclick={() => (open[r.key] = !open[r.key])}>{open[r.key] ? "▾" : "▸"}</button></td>
        </tr>
        {#if open[r.key]}
          <tr class="open detail"><td colspan={hasUtil ? 6 : 5}>
            <MemberForm member={r.member} {materials} legend={r.label} stability={r.stability ?? true} bearing={r.bearing ?? false} autoStability={r.autoStability ?? ""} />
          </td></tr>
        {/if}
      {/each}
    </tbody>
  </table>
</div>

<style>
  .members { overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; font-size: 13px; table-layout: fixed; }
  th:nth-child(1) { width: 36%; } th:last-child { width: 40px; }
  th { text-align: left; font-size: 12px; color: var(--muted); font-weight: 600; padding: 6px 8px; border-bottom: 1px solid var(--line, #e4e1dc); }
  td { padding: 6px 8px; border-bottom: 1px solid var(--line, #ebe8e3); }
  tr.open { background: #faf8f5; }
  .detail td { padding: 4px 8px 12px; }
  .detail :global(fieldset) { min-width: 0; }
  .name { color: var(--ink); text-decoration: none; font-weight: 500; padding: 0; }
</style>
