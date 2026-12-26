<script lang="ts">
  import Hint from "../ui/Hint.svelte";
  import DeckForm from "../floor/DeckForm.svelte";
  import DataLayout from "../ui/DataLayout.svelte";
  import DataSection from "../ui/DataSection.svelte";
  import MemberForm from "./MemberForm.svelte";
  import { DEFLECTION_CATEGORIES, DIRECTIONS, fmtNum, type Action, type BeamElement, type DeckModel, type LoadSpec, type MaterialEntry, type SnowDetail, type SupportKind, type WindDetail, type SeismicDetail, ROOF_ZONES, WIND_ROOFS } from "../types";

  let { element = $bindable(), actions, materials, snow = [], wind = null, seismic = null, deck = null }: { element: BeamElement; actions: Action[]; materials: MaterialEntry[]; snow?: SnowDetail[]; wind?: WindDetail | null; seismic?: SeismicDetail | null; deck?: DeckModel | null } = $props();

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
    if (t === "snow") {
      element.loads[i].load = { type: "snow", alpha_deg: null, factor: 1 };
      return;
    }
    const value = old.type === "snow" ? 1 : old.value;
    const direction = old.type === "snow" ? "gravity_projected" : old.direction;
    const len = element.beam.spans.reduce((a, b) => a + b, 0) + (element.beam.cantilever_left ?? 0) + (element.beam.cantilever_right ?? 0);
    element.loads[i].load =
      t === "point"
        ? { type: "point", value, x: 1, direction }
        : t === "line_range"
          ? { type: "line_range", value, value_end: null, x1: 0, x2: Math.round(len * 50) / 100, direction }
          : { type: t, value, direction };
  }
  const unit = (t: LoadSpec["type"]) => (t === "area" ? "kN/m²" : t === "line" || t === "line_range" ? "kN/m" : t === "snow" ? "× μ1" : "kN");
  const snowOf = (i: number) => snow.find((s) => s.load === i);
  function toggleWind(on: boolean) {
    element.auto_wind = on ? { roof: "duopitch", zone: "H", area: null } : null;
  }
  function setWindRoof(r: "monopitch" | "duopitch") {
    if (!element.auto_wind) return;
    element.auto_wind.roof = r;
    if (r === "monopitch" && (element.auto_wind.zone === "I" || element.auto_wind.zone === "J")) element.auto_wind.zone = "H";
  }
  const manualWind = $derived(element.loads.some((l) => actions[l.action]?.kind === "wind"));
  function toggleCantilever(side: "cantilever_left" | "cantilever_right", on: boolean) {
    element.beam[side] = on ? 0.5 : null;
  }
</script>

<DataLayout sections={[{ id: "beam-geo", label: "Geometrie" }, { id: "beam-member", label: "Piesă" }, { id: "beam-loads", label: "Încărcări" }, { id: "beam-opt", label: "Săgeți" }]}>
  <DataSection id="beam-geo" n={1} title="Geometrie și reazeme">
  <fieldset>
    <legend>Geometrie și reazeme</legend>
    <div class="grid">
      <label><span>Nume element</span><input bind:value={element.name} /></label>
      <label><span>Pantă [°]</span><input type="number" step="1" min="0" max="80" bind:value={element.beam.slope_deg} /></label>
      <label><span>Lățime aferentă / interax [m]</span><input type="number" step="0.05" min="0" bind:value={element.tributary_width} /></label>
      <label class="inline"><input type="checkbox" bind:checked={element.self_weight} /> Greutate proprie automată</label>
    </div>
    <Hint>Lungimile se dau pe proiecția orizontală.</Hint>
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
  </DataSection>

  <DataSection id="beam-member" n={2} title="Piesă: material, secțiune, stabilitate">
  <MemberForm bind:member={element.member} {materials} />

  <DeckForm bind:deck={element.deck} names={{ nom: "grindă", art: "grinda", gen: "grinzii" }} legend="Secțiune T: placă OSB prinsă de grindă, lucrând compus (EC5 Anexa B)" />
  {#if element.deck}
    {#if !element.tributary_width}<p class="warn small">Dă „Lățime aferentă / interax” la geometrie: fără ea placa nu are lățime activă (b<sub>ef</sub> = b).</p>{/if}
    {#if deck}<Hint>Secțiunea T: b<sub>ef</sub> = {fmtNum(deck.b_ef, 0)} mm · K<sub>ser</sub> = {fmtNum(deck.k_ser, 0)} N/mm pe tijă · γ<sub>1</sub> = {fmtNum(deck.sls_inst.gamma[0], 2)} · (EI)<sub>ef</sub> = {fmtNum(deck.sls_inst.ei_ef / 1e9, 0)} kNm² față de {fmtNum(deck.ei_joist / 1e9, 0)} kNm² la grinda singură (+{fmtNum((deck.sls_inst.ei_ef / deck.ei_joist - 1) * 100, 0)}%).</Hint>{/if}
  {/if}
  </DataSection>

  <DataSection id="beam-loads" n={3} title="Încărcări">
  <fieldset>
    <legend>Încărcări climatice din proiect</legend>
    <Hint>Valorile de bază (s<sub>k</sub>, q<sub>b</sub>, teren, clasă) se dau o singură dată în „Date proiect”; aici alegi doar dacă și unde se aplică.</Hint>
    <label class="inline"><input type="checkbox" bind:checked={element.auto_snow} /> Zăpadă din proiect (CR 1-1-3)</label>
    {#if element.auto_snow}{@const d = snow.find((s) => s.auto)}
        <p class="hint mono">
          {#if d}α = {fmtNum(d.alpha_deg, 0)}° · μ1 = {fmtNum(d.mu)} · s = {fmtNum(d.s)} kN/m² · q = {fmtNum(d.q)} kN/m
          {:else if element.loads.some((l) => l.load.type === "snow")}Elementul are o încărcare de zăpadă dată manual; aceea se folosește.{/if}
        </p>
    {/if}
    <label class="inline"><input type="checkbox" checked={element.auto_wind !== null} onchange={(e) => toggleWind(e.currentTarget.checked)} /> Vânt din proiect (CR 1-1-4)</label>
    {#if element.auto_wind}
      <div class="grid">
        <label><span>Acoperiș</span>
          <select value={element.auto_wind.roof} onchange={(e) => setWindRoof(e.currentTarget.value as "monopitch" | "duopitch")}>
            {#each WIND_ROOFS as r}<option value={r.id}>{r.label}</option>{/each}
          </select>
        </label>
        <label><span>Zona (CR 1-1-4 Fig. 4.7/4.8)</span>
          <select bind:value={element.auto_wind.zone}>
            {#each ROOF_ZONES.filter((z) => !z.duoOnly || element.auto_wind?.roof === "duopitch") as z}<option value={z.id}>{z.label}</option>{/each}
          </select>
        </label>
        <label><span>Aria încărcată [m²] (gol = lungime × interax)</span>
          <input type="number" step="0.5" min="0" placeholder={wind ? fmtNum(wind.area) : ""} bind:value={element.auto_wind.area} />
        </label>
      </div>
      <p class="hint mono">
        {#if manualWind}Elementul are încărcări date manual pe o acțiune de vânt; acelea se folosesc.
        {:else if wind}α = {fmtNum(wind.alpha_deg, 0)}° · A = {fmtNum(wind.area)} m² · c<sub>pe</sub> = {fmtNum(wind.wind.cpe.cpe_pos)} / {fmtNum(wind.wind.cpe.cpe_neg)}
          · c<sub>pi</sub> = {fmtNum(wind.wind.cpi_pressure, 1)} / +{fmtNum(wind.wind.cpi_suction, 1)} · q<sub>p</sub> = {fmtNum(wind.wind.profile.qp, 3)} kN/m²<br />
          presiune: w = {fmtNum(wind.wind.w_pressure, 3)} kN/m² → {fmtNum(wind.q_pressure, 3)} kN/m ·
          suctiune: w = {fmtNum(wind.wind.w_suction, 3)} kN/m² → {fmtNum(wind.q_suction, 3)} kN/m (perpendicular pe bară)
        {/if}
      </p>
    {/if}
    <label class="inline"><input type="checkbox" bind:checked={element.auto_seismic} /> Seism din proiect (P100-1 simplificat, forță orizontală)</label>
    {#if element.auto_seismic}
      <p class="hint mono">
        {#if seismic}c = {fmtNum(seismic.coefficient, 3)} · G + 0,4·S = {fmtNum(seismic.weight, 3)} kN/m → q<sub>h</sub> = ±{fmtNum(seismic.q, 3)} kN/m (orizontal, AE+ / AE−)
        {:else}Activează seismul în „Date proiect”.{/if}
      </p>
    {/if}
  </fieldset>

  <fieldset>
    <legend>Încărcări caracteristice</legend>
    <Hint>
      Pe suprafață se înmulțesc cu lățimea aferentă. Pe proiecție = zăpadă; pe lungime = greutăți;
      perpendicular = vânt (pozitiv = presiune, negativ = suctiune). „Pe porțiune / trapez” se aplică
      între x1 și x2 (pe proiecție, de la capătul din stânga); dacă dai și a doua valoare, variază liniar
      între ele (gol = constantă). Zăpada vine de regulă din
      „Zăpadă din proiect”; tipul „Zăpadă CR 1-1-3” de aici e doar pentru cazuri speciale (alt unghi
      sau factor, de ex. 0,5·μ1 la acoperișul în două ape) și înlocuiește zăpada automată.
    </Hint>
    <table class="input">
      <thead><tr><th>Acțiune</th><th>Tip</th><th>Valoare / factor</th><th>x [m] (x1 – x2) / α [°]</th><th>Direcție</th><th></th></tr></thead>
      <tbody>
        {#each element.loads as l, i}
          <tr>
            <td><select bind:value={l.action}>{#each actions as a, ai}<option value={ai}>{a.name}</option>{/each}</select></td>
            <td>
              <select value={l.load.type} onchange={(e) => setType(i, (e.currentTarget as HTMLSelectElement).value as LoadSpec["type"])}>
                <option value="area">Pe suprafață</option><option value="line">Liniară</option><option value="line_range">Pe porțiune / trapez</option><option value="point">Concentrată</option>
                <option value="snow">Zăpadă CR 1-1-3</option>
              </select>
            </td>
            {#if l.load.type === "snow"}
              <td><input type="number" step="0.5" min="0" aria-label="Factor μ1" bind:value={l.load.factor} /> <span class="muted small">{unit(l.load.type)}</span></td>
              <td><input type="number" step="1" min="0" max="90" aria-label="Unghi acoperiș" placeholder={String(element.beam.slope_deg)} bind:value={l.load.alpha_deg} /></td>
              <td class="small">
                {#if snowOf(i)}{@const d = snowOf(i)!}
                  <span class="mono">μ1 = {fmtNum(d.mu)} · s = {fmtNum(d.s)} kN/m² · q = {fmtNum(d.q)} kN/m</span>
                {:else}<span class="muted">vertical, pe proiecție</span>{/if}
              </td>
            {:else}
              <td>
                <input type="number" step="0.05" aria-label={l.load.type === "line_range" ? "Valoare la x1" : "Valoare"} bind:value={l.load.value} />
                {#if l.load.type === "line_range"}→ <input type="number" step="0.05" aria-label="Valoare la x2" placeholder={String(l.load.value)} bind:value={l.load.value_end} />{/if}
                <span class="muted small">{unit(l.load.type)}</span>
              </td>
              <td>
                {#if l.load.type === "point"}<input type="number" step="0.1" bind:value={l.load.x} />
                {:else if l.load.type === "line_range"}<input type="number" step="0.1" aria-label="x1" bind:value={l.load.x1} /> – <input type="number" step="0.1" aria-label="x2" bind:value={l.load.x2} />{/if}
              </td>
              <td><select bind:value={l.load.direction}>{#each DIRECTIONS as d}<option value={d.id}>{d.label}</option>{/each}</select></td>
            {/if}
            <td><button class="small" aria-label="Șterge încărcarea" onclick={() => element.loads.splice(i, 1)}>✕</button></td>
          </tr>
        {/each}
      </tbody>
    </table>
    <button class="secondary" onclick={addLoad}>+ Încărcare</button>
  </fieldset>
  </DataSection>

  <DataSection id="beam-opt" n={4} title="Săgeți (SLS)">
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
  </DataSection>
</DataLayout>
