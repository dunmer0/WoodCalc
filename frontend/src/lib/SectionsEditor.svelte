<script lang="ts">
  // Grupele de secțiuni ale unei structuri 3D: adaugă, editează, duplică, șterge (cu mutarea barelor).
  import Hint from "./Hint.svelte";
  import { newMember, type SectionGroup, type StructureSpec } from "./structure3d";
  import { DEFLECTION_CATEGORIES, pct, utilClass, type MaterialEntry } from "./types";

  let { spec, materials, util = () => null }: {
    spec: StructureSpec;
    materials: MaterialEntry[];
    util?: (k: number) => number | null;
  } = $props();

  const used = (k: number) => spec.bars.filter((b) => b.section === k).length;
  let moveTo = $state<Record<number, number>>({});

  function add() {
    spec.sections.push({ name: `Secțiune ${spec.sections.length + 1}`, member: newMember(100, 200), sls: null, pieces: 1 });
  }
  function duplicate(k: number) {
    const g = $state.snapshot(spec.sections[k]) as SectionGroup;
    spec.sections.splice(k + 1, 0, { ...structuredClone(g), name: `${g.name} (copie)` });
    for (const b of spec.bars) if (b.section > k) b.section++;
  }
  function remove(k: number) {
    if (spec.sections.length <= 1) return;
    const to = used(k) ? (moveTo[k] ?? (k === 0 ? 1 : 0)) : -1;
    for (const b of spec.bars) {
      if (b.section === k) b.section = to;
    }
    spec.sections.splice(k, 1);
    for (const b of spec.bars) if (b.section > k) b.section--;
    moveTo = {};
  }
</script>

<div class="sections">
  <table>
    <thead>
      <tr><th>Nume</th><th>Material</th><th>Piese</th><th>b [mm]</th><th>h [mm]</th><th>Cls.</th><th>Săgeată</th><th>Bare</th><th>Util.</th><th></th></tr>
    </thead>
    <tbody>
      {#each spec.sections as g, k (k)}
        {@const u = util(k)}
        <tr>
          <td><input class="name" bind:value={g.name} aria-label="Numele secțiunii" /></td>
          <td>
            <select bind:value={g.member.material} aria-label="Materialul">
              <optgroup label="Lemn masiv (EN 338)">{#each materials.filter((m) => m.kind === "solid") as m}<option value={m.id}>{m.name}</option>{/each}</optgroup>
              <optgroup label="Lemn lamelat (EN 14080)">{#each materials.filter((m) => m.kind === "glulam") as m}<option value={m.id}>{m.name}</option>{/each}</optgroup>
            </select>
          </td>
          <td><input class="n" type="number" min="1" max="6" step="1" value={g.pieces ?? 1} onchange={(e) => (g.pieces = Math.max(1, Math.round(Number(e.currentTarget.value) || 1)))} aria-label="Piese alăturate" title="Piese alăturate pe fața b (legate între ele)" /></td>
          <td><input class="n" type="number" min="10" step="10" bind:value={g.member.section.b} aria-label="b, o piesă" /></td>
          <td><input class="n" type="number" min="10" step="10" bind:value={g.member.section.h} aria-label="h" /></td>
          <td>
            <select bind:value={g.member.service_class} aria-label="Clasa de exploatare"><option value="SC1">1</option><option value="SC2">2</option><option value="SC3">3</option></select>
          </td>
          <td>
            <select value={g.sls ?? ""} onchange={(e) => (g.sls = e.currentTarget.value || null)} aria-label="Limita săgeții">
              <option value="">fără</option>
              {#each DEFLECTION_CATEGORIES as c}<option value={c.id}>{c.label}</option>{/each}
            </select>
          </td>
          <td class="mono">{used(k)}</td>
          <td class="mono {u != null ? utilClass(u) : ''}">{u != null ? pct(u) : "—"}</td>
          <td class="act">
            <button class="ghost small" title="Duplică" onclick={() => duplicate(k)}>⧉</button>
            {#if spec.sections.length > 1}
              {#if used(k)}
                <select class="move" value={moveTo[k] ?? (k === 0 ? 1 : 0)} onchange={(e) => (moveTo[k] = Number(e.currentTarget.value))} aria-label="Barele trec la" title="La ștergere, barele trec la secțiunea aleasă">
                  {#each spec.sections as o, q}{#if q !== k}<option value={q}>→ {o.name}</option>{/if}{/each}
                </select>
              {/if}
              <button class="ghost small" title={used(k) ? "Șterge (barele trec la secțiunea aleasă)" : "Șterge"} onclick={() => remove(k)}>✕</button>
            {/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
  <button class="outline small" onclick={add}>+ Secțiune nouă</button>
  <Hint>b e lățimea unei piese; cu mai multe piese alăturate (de ex. clești 2×50×200) secțiunea de calcul e n·b × h, cu piesele legate între ele, iar torsiunea se ia pe fiecare piesă. Piesele distanțate (stâlpi compuși, EC5 Anexa C) nu sunt tratate. Săgeata se verifică doar pentru grupele cu o limită aleasă.</Hint>
</div>

<style>
  .sections { overflow-x: auto; display: flex; flex-direction: column; gap: 8px; align-items: flex-start; }
  table { border-collapse: collapse; font-size: 13px; }
  th { text-align: left; font-size: 12px; color: var(--muted); font-weight: 600; padding: 4px 6px; border-bottom: 1px solid var(--line, #e4e1dc); white-space: nowrap; }
  td { padding: 3px 6px; border-bottom: 1px solid var(--line, #ebe8e3); }
  input.name { width: 150px; }
  input.n { width: 70px; }
  select.move { max-width: 120px; }
  .act { white-space: nowrap; }
</style>
