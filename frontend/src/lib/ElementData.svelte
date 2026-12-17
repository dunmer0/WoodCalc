<script lang="ts">
  import MemberForm from "./MemberForm.svelte";
  import { DEFLECTION_CATEGORIES, DIRECTIONS, type Action, type BeamElement, type LoadSpec, type MaterialEntry, type SupportKind } from "./types";

  let { element = $bindable(), actions, materials }: { element: BeamElement; actions: Action[]; materials: MaterialEntry[] } = $props();

  const SUPPORTS: { id: SupportKind; label: string }[] = [
    { id: "pinned", label: "Articulație" },
    { id: "roller", label: "Reazem simplu" },
    { id: "fixed", label: "Încastrare" },
  ];

  function addSpan() {
    element.beam.spans.push(element.beam.spans.at(-1) ?? 4);
    element.beam.supports.push("roller");
  }
  function removeSpan(i: number) {
    if (element.beam.spans.length <= 1) return;
    element.beam.spans.splice(i, 1);
    element.beam.supports.splice(i + 1, 1);
  }
  function addLoad() {
    element.loads.push({ action: 0, load: { type: "area", value: 1, direction: "gravity_length" } });
  }
  function setType(i: number, t: LoadSpec["type"]) {
    const old = element.loads[i].load;
    element.loads[i].load = t === "point" ? { type: "point", value: old.value, x: 1, direction: old.direction } : { type: t, value: old.value, direction: old.direction };
  }
  const unit = (t: LoadSpec["type"]) => (t === "area" ? "kN/m²" : t === "line" ? "kN/m" : "kN");
  function toggleCantilever(side: "cantilever_left" | "cantilever_right", on: boolean) {
    element.beam[side] = on ? 0.5 : null;
  }
</script>

<div class="form-stack">
  <fieldset>
    <legend>Geometrie și reazeme</legend>
    <div class="grid">
      <label><span>Nume element</span><input bind:value={element.name} /></label>
      <label><span>Pantă [°]</span><input type="number" step="1" min="0" max="80" bind:value={element.beam.slope_deg} /></label>
      <label><span>Lățime aferentă / interax [m]</span><input type="number" step="0.05" min="0" bind:value={element.tributary_width} /></label>
      <label class="inline"><input type="checkbox" bind:checked={element.self_weight} /> Greutate proprie automată</label>
    </div>
    <p class="hint">Lungimile se dau pe proiecția orizontală.</p>
    <table class="input">
      <thead><tr><th>Reazem</th><th>Tip</th><th>Deschidere următoare [m]</th><th></th></tr></thead>
      <tbody>
        {#each element.beam.supports as _, i}
          <tr>
            <td>R{i + 1}</td>
            <td><select bind:value={element.beam.supports[i]}>{#each SUPPORTS as s}<option value={s.id}>{s.label}</option>{/each}</select></td>
            <td>{#if i < element.beam.spans.length}<input type="number" step="0.1" min="0.1" bind:value={element.beam.spans[i]} />{/if}</td>
            <td>{#if i < element.beam.spans.length && element.beam.spans.length > 1}<button class="small" aria-label="Șterge deschiderea {i + 1}" onclick={() => removeSpan(i)}>✕</button>{/if}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    <button class="secondary" onclick={addSpan}>+ Deschidere</button>
    <div class="grid">
      <label class="inline"><input type="checkbox" checked={element.beam.cantilever_left !== null} onchange={(e) => toggleCantilever("cantilever_left", e.currentTarget.checked)} /> Consolă stânga</label>
      {#if element.beam.cantilever_left !== null}<label><span>Consolă stânga [m]</span><input type="number" step="0.1" bind:value={element.beam.cantilever_left} /></label>{/if}
      <label class="inline"><input type="checkbox" checked={element.beam.cantilever_right !== null} onchange={(e) => toggleCantilever("cantilever_right", e.currentTarget.checked)} /> Consolă dreapta</label>
      {#if element.beam.cantilever_right !== null}<label><span>Consolă dreapta [m]</span><input type="number" step="0.1" bind:value={element.beam.cantilever_right} /></label>{/if}
    </div>
  </fieldset>

  <MemberForm bind:member={element.member} {materials} />

  <fieldset>
    <legend>Încărcări caracteristice</legend>
    <p class="hint">
      Pe suprafață se înmulțesc cu lățimea aferentă. Pe proiecție = zăpadă; pe lungime = greutăți;
      perpendicular = vânt (pozitiv = presiune, negativ = suctiune).
    </p>
    <table class="input">
      <thead><tr><th>Acțiune</th><th>Tip</th><th>Valoare</th><th>x [m]</th><th>Direcție</th><th></th></tr></thead>
      <tbody>
        {#each element.loads as l, i}
          <tr>
            <td><select bind:value={l.action}>{#each actions as a, ai}<option value={ai}>{a.name}</option>{/each}</select></td>
            <td>
              <select value={l.load.type} onchange={(e) => setType(i, (e.currentTarget as HTMLSelectElement).value as LoadSpec["type"])}>
                <option value="area">Pe suprafață</option><option value="line">Liniară</option><option value="point">Concentrată</option>
              </select>
            </td>
            <td><input type="number" step="0.05" bind:value={l.load.value} /> <span class="muted small">{unit(l.load.type)}</span></td>
            <td>{#if l.load.type === "point"}<input type="number" step="0.1" bind:value={l.load.x} />{/if}</td>
            <td><select bind:value={l.load.direction}>{#each DIRECTIONS as d}<option value={d.id}>{d.label}</option>{/each}</select></td>
            <td><button class="small" aria-label="Șterge încărcarea" onclick={() => element.loads.splice(i, 1)}>✕</button></td>
          </tr>
        {/each}
      </tbody>
    </table>
    <button class="secondary" onclick={addLoad}>+ Încărcare</button>
  </fieldset>

  <fieldset>
    <legend>Săgeți (SLS)</legend>
    <div class="grid">
      <label><span>Tip element (NB Tabel 7.3)</span>
        <select bind:value={element.sls.category}>{#each DEFLECTION_CATEGORIES as c}<option value={c.id}>{c.label}</option>{/each}</select>
      </label>
      <label class="inline"><input type="checkbox" bind:checked={element.sls.provisional} /> Construcție provizorie</label>
      <label><span>Contrasăgeată w<sub>c</sub> [mm]</span><input type="number" step="1" min="0" bind:value={element.sls.precamber} /></label>
    </div>
  </fieldset>
</div>
