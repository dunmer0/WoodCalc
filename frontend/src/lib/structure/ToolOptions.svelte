<script lang="ts">
  // Bara de opțiuni a uneltei active din fila Model 3D: ce se poate alege înainte de click
  // (niveluri, secțiune, articulații, număr de copii…). Valorile stau în ModelOptions.
  import Icon from "../model/Icon.svelte";
  import type { Command } from "../model/commands";
  import type { Action } from "../types";
  import type { Tool } from "./frame3d/types";
  import type { ModelOptions } from "./modelOptions.svelte";
  import { groupLabel, type StructureSpec } from "./structure3d";
  import { WALL_KINDS } from "./structureShell";

  interface Props {
    o: ModelOptions;
    tool: Tool;
    cmd: Command;
    spec: StructureSpec;
    actions: Action[];
    /** Cotele propuse în listele de niveluri */
    levels: number[];
    /** Valorile în vigoare: alegerea omului sau propunerea paginii */
    postBase: number;
    postTop: number;
    deckZ: number;
    postSection: number;
    beamSection: number;
    braceSection: number;
    fillSection: number;
    roofBusy: boolean;
    /** Câmpul în care se tastează lungimea; pagina îl focalizează la prima cifră apăsată */
    lenEl?: HTMLInputElement | null;
    onsections: () => void;
    ontype: () => void;
    onclose: () => void;
  }
  let { o, tool, cmd, spec, actions, levels, postBase, postTop, deckZ, postSection, beamSection, braceSection, fillSection, roofBusy, lenEl = $bindable(null), onsections, ontype, onclose }: Props = $props();
</script>

<div class="opts panel">
  <span class="now"><Icon name={cmd.icon} size={18} />{cmd.label}</span>
  {#if tool === "wall"}
    <label class="inline small">Tip <select bind:value={o.wallKind}>{#each WALL_KINDS as k}<option value={k.id}>{k.label}</option>{/each}</select></label>
    <label class="inline small">Bază <input class="num" type="number" step="0.1" list="sv-levels" value={postBase} onchange={(e) => (o.postBaseSet = Number(e.currentTarget.value))} /> m</label>
    <label class="inline small">Vârf <input class="num" type="number" step="0.1" list="sv-levels" value={postTop} onchange={(e) => (o.postTopSet = Number(e.currentTarget.value))} /> m</label>
    <datalist id="sv-levels">{#each levels as v}<option value={v}></option>{/each}</datalist>
  {:else if tool === "deck"}
    <label class="inline small">Tip <select bind:value={o.deckKind}><option value="panel">planșeu din panouri PAECO</option><option value="joists">planșeu din dulapi</option><option value="roof">acoperiș din panouri PAECO</option></select></label>
    <label class="inline small">Cota de reazem <input class="num" type="number" step="0.1" list="sv-levels" value={deckZ} onchange={(e) => (o.deckZSet = Number(e.currentTarget.value))} /> m</label>
    <datalist id="sv-levels">{#each levels as v}<option value={v}></option>{/each}</datalist>
  {:else if tool === "post" || tool === "beam"}
    {#if tool === "post"}<label class="inline small">Bază <input class="num" type="number" step="0.1" list="sv-levels" value={postBase} onchange={(e) => (o.postBaseSet = Number(e.currentTarget.value))} /> m</label>{/if}
    <label class="inline small">{tool === "post" ? "Vârf" : "Nivel"} <input class="num" type="number" step="0.1" list="sv-levels" value={postTop} onchange={(e) => (o.postTopSet = Number(e.currentTarget.value))} /> m</label>
    <datalist id="sv-levels">{#each levels as v}<option value={v}></option>{/each}</datalist>
    {@const cur = tool === "post" ? postSection : beamSection}
    <label class="inline small">Secțiune <select value={cur} onchange={(e) => { const v = Number(e.currentTarget.value); if (tool === "post") o.postSectionSet = v; else o.beamSectionSet = v; }}>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
    <button class="small outline" onclick={onsections} title="Adaugă sau modifică secțiunile">Secțiuni…</button>
    {#if tool === "post"}
      <label class="inline small">Reazem la bază <select bind:value={o.postSupport}><option value="pinned">articulat</option><option value="fixed">încastrat</option><option value="free">niciunul</option></select></label>
      <label class="inline small"><input type="checkbox" bind:checked={o.postHingeTop} /> articulat sus</label>
    {:else}
      <label class="inline small"><input type="checkbox" bind:checked={o.beamHinged} /> articulată în punctele apăsate</label>
    {/if}
  {:else if tool === "brace"}
    <label class="inline small">Distanța pe stâlp și pe grindă <input class="num" type="number" step="0.05" min="0.1" bind:value={o.braceLen} /> m</label>
    <label class="inline small">Secțiune <select value={braceSection} onchange={(e) => (o.braceSectionSet = Number(e.currentTarget.value))}>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
  {/if}
  {#if tool === "copy"}
    <label class="inline small">Copii <input class="num" type="number" min="1" max="50" step="1" bind:value={o.tf.count} /></label>
    <label class="inline small" title="Modifici o copie și se schimbă toate"><input type="checkbox" bind:checked={o.tf.group} /> grup repetat</label>
    {#if !o.tf.group}<label class="inline small"><input type="checkbox" bind:checked={o.tf.link} /> leagă copiile cu bare</label>{/if}
  {:else if tool === "rotate"}
    <label class="inline small"><input type="checkbox" bind:checked={o.tf.rotCopy} /> copiază</label>
    {#if o.tf.rotCopy}<label class="inline small"><input type="checkbox" bind:checked={o.tf.group} /> grup repetat</label>{/if}
    {#if o.tf.rotCopy}<label class="inline small">de <input class="num" type="number" min="1" max="50" step="1" bind:value={o.tf.count} /> ori</label>{/if}
  {:else if tool === "mirror"}
    <label class="inline small"><input type="checkbox" bind:checked={o.tf.mirrorCopy} /> păstrează originalul</label>
    {#if o.tf.mirrorCopy}<label class="inline small"><input type="checkbox" bind:checked={o.tf.group} /> grup repetat</label>{/if}
  {:else if tool === "roof"}
    <label class="inline small">Pantă <input class="num" type="number" step="1" min="5" max="75" bind:value={o.roofOpt.slope} />°</label>
    <label class="inline small">Interax căpriori <input class="num" type="number" step="0.05" min="0.2" bind:value={o.roofOpt.spacing} /> m</label>
    <label class="inline small">Căpriori <select value={o.roofOpt.rafter ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); o.roofOpt.rafter = v < 0 ? null : v; }}><option value={-1}>noi (100×180)</option>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
    <label class="inline small"><input type="checkbox" bind:checked={o.roofOpt.purlin} /> pană intermediară la</label>
    {#if o.roofOpt.purlin}<input class="num" type="number" step="0.1" min="0.2" bind:value={o.roofOpt.purlinX} aria-label="Distanța în plan de la streașină la pană" /><span class="small">m de streașină</span>{/if}
    <label class="inline small"><input type="checkbox" bind:checked={o.roofOpt.ridge} /> pană de coamă</label>
    <label class="inline small" title="Pe orizontală, în afara conturului; la frontoane nu iese">Streașină <input class="num" type="number" step="0.1" min="0" bind:value={o.roofOpt.overhang} /> m</label>
    <label class="inline small">Popi la cel mult <input class="num" type="number" step="0.5" min="0.5" bind:value={o.roofOpt.frame} /> m</label>
    <label class="inline small" title="Doar la un contur cu 4 colțuri"><input type="checkbox" bind:checked={o.roofOpt.gables} /> fronton pe laturile scurte</label>
    {#if roofBusy}<span class="muted small">se generează…</span>{/if}
  {:else if tool === "opening"}
    <label class="inline small"><input type="checkbox" bind:checked={o.holeGlazed} /> cu fereastră (zăpada și vântul rămân)</label>
    <label class="inline small"><input type="checkbox" bind:checked={o.holeFrame} /> taie barele și pune bordaj</label>
    {#if o.holeFrame}
      <label class="inline small">Juguri <select value={o.holeSection ?? -1} onchange={(e) => { const v = Number(e.currentTarget.value); o.holeSection = v < 0 ? null : v; }}><option value={-1}>ca barele tăiate</option>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
      <label class="inline small"><input type="checkbox" bind:checked={o.holeSides} /> bare scurte pe laterale</label>
      <label class="inline small"><input type="checkbox" bind:checked={o.holeDouble} /> dublează barele de pe margini</label>
    {/if}
  {:else if tool === "measure"}
    <label class="inline small"><input type="checkbox" bind:checked={o.keepDim} /> păstrează cota în model</label>
  {:else if tool === "fill"}
    <label class="inline small">Interax <input class="num" type="number" step="0.05" min="0.1" bind:value={o.fillSpacing} /> m</label>
    {#if o.drawLike}
      <span class="chip small">la fel ca {o.drawLikeName} <button class="ghost small" aria-label="Renunță" onclick={() => (o.drawLike = null)}>✕</button></span>
    {:else}
      <label class="inline small">Secțiune <select value={fillSection} onchange={(e) => (o.fillSectionSet = Number(e.currentTarget.value))}>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
      <label class="inline small"><input type="checkbox" bind:checked={o.fillHinged} /> articulate la capete</label>
    {/if}
    <label class="inline small"><input type="checkbox" bind:checked={o.fillEnds} /> și la capete</label>
  {/if}
  {#if tool === "bar" && o.drawLike}
    <span class="chip small">la fel ca {o.drawLikeName} <button class="ghost small" aria-label="Renunță" onclick={() => (o.drawLike = null)}>✕</button></span>
  {:else if tool === "bar"}
    <label class="inline small">Secțiune <select bind:value={o.drawSection}>{#each spec.sections as g, k}<option value={k}>{g.name} · {groupLabel(g)}</option>{/each}</select></label>
    <button class="small outline" onclick={onsections} title="Adaugă sau modifică secțiunile">Secțiuni…</button>
    <label class="inline small"><input type="checkbox" bind:checked={o.drawHinged} /> articulată la capete</label>
  {/if}
  {#if tool === "bar" || tool === "beam" || tool === "move" || tool === "copy" || tool === "rotate" || tool === "stretch" || tool === "wall"}
    <label class="inline small" title={tool === "rotate" ? "După centru, tastează unghiul [°] și apasă Enter" : "Tastează lungimea și apasă Enter: pe direcția cursorului; „2,4<30” = 2,4 m la 30° în planul de lucru"}>{tool === "rotate" ? "Unghi" : "L"} <input class="num" bind:this={lenEl} bind:value={o.lenText} placeholder={tool === "rotate" ? "°" : "m"} onkeydown={(e) => { if (e.key === "Enter") { e.preventDefault(); ontype(); } else if (e.key === "Escape") { o.lenText = ""; lenEl?.blur(); } }} /></label>
  {/if}
  {#if tool === "load"}
    <label class="inline small">Acțiunea <select bind:value={o.loadActionPick}>{#each actions as a, ai}<option value={ai}>{a.name}</option>{/each}</select></label>
  {/if}
  <button class="ghost small" aria-label="Gata" title="Înapoi la selecție (Esc)" onclick={onclose}>✕</button>
</div>

<style>
  .chip { display: inline-flex; align-items: center; gap: 2px; padding: 1px 2px 1px 8px; border-radius: 12px; background: #e6f0fb; color: #1d4f8c; }
  .num { width: 70px; }
  .opts { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 14px; padding: 6px 8px 6px 12px; background: #fff; box-shadow: 0 2px 8px rgba(20, 40, 60, .08); }
  .opts select { min-height: 0; padding: 3px 6px; }
  .opts .num { width: 80px; min-height: 0; padding: 3px 6px; }
  .now { display: inline-flex; align-items: center; gap: 7px; font-weight: 600; color: var(--blue); }
</style>
