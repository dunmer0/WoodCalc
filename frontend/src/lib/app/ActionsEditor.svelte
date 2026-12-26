<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  // Acțiunile proiectului (CR 0): nume, tip (dă ψ și durata) și grupul de acțiuni care se exclud reciproc.
  import { removeAction, store } from "../project.svelte";
  import { ACTION_KINDS } from "../types";

  const p = $derived(store.project);
  const addAction = () => p.actions.push({ name: `Q${p.actions.length + 1}`, kind: "imposed_residential", duration: null, exclusive_group: null });
</script>

<Hint>
  Acțiunile se folosesc la toate elementele. Tipul dă coeficienții ψ (CR 0 Tabelul 7.1) și clasa de durată. Acțiunile cu același
  grup exclusiv nu apar împreună în aceeași combinație (de exemplu vântul din direcții diferite).
</Hint>
<table class="actions">
  <thead><tr><th>Nume</th><th>Tip</th><th>Grup exclusiv</th><th></th></tr></thead>
  <tbody>
    {#each p.actions as a, i}
      <tr>
        <td><input aria-label="Nume acțiune" bind:value={a.name} /></td>
        <td><select aria-label="Tip acțiune" bind:value={a.kind}>{#each ACTION_KINDS as k}<option value={k.id}>{k.label}</option>{/each}</select></td>
        <td><input aria-label="Grup exclusiv" placeholder="—" bind:value={a.exclusive_group} /></td>
        <td><button class="small ghost" aria-label="Șterge acțiunea {a.name}" onclick={() => removeAction(i)}>✕</button></td>
      </tr>
    {/each}
  </tbody>
</table>
<button class="dashed" onclick={addAction}>+ Acțiune</button>

<style>
  .actions { width: 100%; border-collapse: collapse; font-size: 13px; margin-bottom: 10px; }
  .actions th { text-align: left; font-size: 12px; color: var(--muted, #666); padding: 4px 6px; }
  .actions td { padding: 3px 6px; border-bottom: 1px solid var(--line, #eee); }
  .actions input, .actions select { width: 100%; }
  .actions td:last-child { width: 32px; }
</style>
