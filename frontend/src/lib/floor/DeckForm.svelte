<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  import FastenerForm from "../joints/FastenerForm.svelte";
  import { defaultDeck, type DeckComposite } from "../types";

  /** Placa OSB/3 prinsă cu tije deasupra grinzii, lucrând compus ca secțiune T (EC5 Anexa B). */
  type Names = { nom: string; art: string; gen: string };
  const JOIST: Names = { nom: "dulap", art: "dulapul", gen: "dulapului" };
  /** `names`: piesa la nominativ, articulată și la genitiv (dulap / dulapul / dulapului) */
  let { deck = $bindable(), names = JOIST, legend = "Placă OSB prinsă de dulapi, lucrând compus (EC5 Anexa B)" }: { deck: DeckComposite | null | undefined; names?: Names; legend?: string } = $props();
  const cap = (s: string) => s[0].toUpperCase() + s.slice(1);
</script>

<fieldset>
  <legend>{legend}</legend>
  <label class="inline"><input type="checkbox" checked={!!deck} onchange={(e) => (deck = e.currentTarget.checked ? defaultDeck() : null)} /> {cap(names.art)} și placa lucrează ca secțiune T (metoda γ)</label>
  {#if deck}
    <div class="grid">
      <label><span>Grosimea OSB/3 [mm]</span><input type="number" step="1" min="8" max="40" bind:value={deck.t} /></label>
      <label><span>{deck.spacing_max ? "Pasul tijelor la reazeme, s_min [mm]" : `Pasul tijelor în lungul ${names.gen} [mm]`}</span><input type="number" step="10" min="20" bind:value={deck.spacing} /></label>
      <label class="inline"><input type="checkbox" checked={!!deck.spacing_max} onchange={(e) => { if (deck) deck.spacing_max = e.currentTarget.checked ? Math.min(4 * deck.spacing, 200) : null; }} /> Pas variabil (des la reazeme, rar la mijloc)</label>
      {#if deck.spacing_max}<label><span>Pasul la mijloc, s_max ≤ 4·s_min [mm]</span><input type="number" step="10" min={deck.spacing} max={4 * deck.spacing} bind:value={deck.spacing_max} /></label>{/if}
      <label><span>Rânduri de tije pe {names.nom}</span><input type="number" step="1" min="1" max="3" bind:value={deck.rows} /></label>
      <label class="inline"><input type="checkbox" bind:checked={deck.edge} /> {cap(names.nom)} de margine (placă pe o singură parte)</label>
    </div>
    <FastenerForm bind:fastener={deck.fastener} kinds={["nail_ring", "nail_smooth", "screw"]} />
    <Hint>Lățimea activă a plăcii: b<sub>ef</sub> = b + min(0,15·ℓ; 25·t; interax − b) (EC5 9.1.2). La SLU K<sub>u</sub> = 2/3·K<sub>ser</sub>, verificat la t = 0 și t = ∞. Cu pas variabil, γ se ia cu s_ef = 0,75·s_min + 0,25·s_max (EC5 9.1.3), iar forța pe tijă cu pasul local, care crește liniar de la s_min (V maxim) la s_max (V = 0). Placa ține {names.art} lateral (fără flambaj lateral). Greutatea plăcii trebuie pusă în încărcările permanente.</Hint>
  {/if}
</fieldset>
