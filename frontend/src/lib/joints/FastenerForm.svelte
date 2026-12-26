<script lang="ts">
  // Datele unei tije: tip, diametru, lungime, oțel și parametrii specifici (șaibă, filet, fax,k).
  import { FASTENER_KINDS, STEEL_GRADES, defaultFastener, type Fastener, type FastenerKind } from "../types";
  import { ETA_SCREWS, SCREW_ETA, screwFromEta } from "./screwsEta";

  let { fastener = $bindable(), kinds = null }: { fastener: Fastener; kinds?: FastenerKind[] | null } = $props();
  const list = $derived(kinds ? FASTENER_KINDS.filter((k) => kinds!.includes(k.id)) : FASTENER_KINDS);
  const nail = $derived(fastener.kind === "nail_smooth" || fastener.kind === "nail_ring");
  const long = $derived(fastener.kind === "bolt" || fastener.kind === "dowel");

  function setKind(k: FastenerKind) {
    fastener = defaultFastener(k);
  }
  const num = (v: string) => (v === "" ? null : Number(v));

  // „ID|indexCap” al șurubului din catalog, dacă tija vine din ETA
  const etaKey = $derived.by(() => {
    if (fastener.kind !== "screw" || !fastener.eta_screw) return "";
    for (const sc of ETA_SCREWS)
      for (let h = 0; h < sc.heads.length; h++)
        if (fastener.eta_screw === `${sc.id} · ${sc.heads[h].label}`) return `${sc.id}|${h}`;
    return "";
  });
  const etaSel = $derived(ETA_SCREWS.find((x) => etaKey.startsWith(`${x.id}|`)));
  function chooseScrew(v: string) {
    if (!v) {
      fastener = { ...fastener, m_y_k_nm: null, f_tens_k_kn: null, rho_a: null, f_ax_k: null, f_head_k: null, eta_screw: null, f_u: 800 };
      return;
    }
    const [id, h] = v.split("|");
    const sc = ETA_SCREWS.find((x) => x.id === id);
    if (sc) fastener = screwFromEta(sc, fastener.length, Number(h), fastener);
  }
  function setLength(v: number) {
    if (etaSel) fastener = screwFromEta(etaSel, v, Number(etaKey.split("|")[1]), fastener);
    else fastener.length = v;
  }
</script>

<div class="grid">
  <label><span>Tijă</span>
    <select value={fastener.kind} onchange={(e) => setKind(e.currentTarget.value as FastenerKind)}>
      {#each list as k}<option value={k.id}>{k.label}</option>{/each}
    </select>
  </label>
  {#if fastener.kind === "screw"}
    <label class="wide"><span>Șurub Rothoblaas ({SCREW_ETA})</span>
      <select value={etaKey} onchange={(e) => chooseScrew(e.currentTarget.value)}>
        <option value="">— generic (EC5) —</option>
        {#each ETA_SCREWS as sc}
          {#each sc.heads as h, i}<option value={`${sc.id}|${i}`}>{sc.id} · {h.label} Ø{h.dk}</option>{/each}
        {/each}
      </select>
    </label>
  {/if}
  {#if etaSel}
    <p class="hint wide">
      ETA anexa {etaSel.page}: d {etaSel.d}, miez {etaSel.d_core}, L {etaSel.L[0]}–{etaSel.L[1]} mm{etaSel.LG ? `, filet ${etaSel.LG[0]}–${etaSel.LG[1]} mm` : ", filet total"};
      M<sub>y,k</sub> {etaSel.my_k} Nm, f<sub>tens,k</sub> {etaSel.f_tens_k} kN, f<sub>ax,k</sub> {fastener.f_ax_k}, f<sub>head,k</sub> {fastener.f_head_k} N/mm² (ρ<sub>a</sub> 350).
    </p>
    <label><span>Lungime [mm]</span><input type="number" step="10" min={etaSel.L[0]} max={etaSel.L[1]} value={fastener.length} onchange={(e) => setLength(Number(e.currentTarget.value))} /></label>
  {:else}
    <label><span>d [mm]{fastener.kind === "screw" ? " (exterior)" : ""}</span><input type="number" step={nail ? 0.1 : 1} min="1" bind:value={fastener.d} /></label>
    {#if !long}
      <label><span>Lungime [mm]</span><input type="number" step="5" min="10" bind:value={fastener.length} /></label>
    {/if}
  {/if}
  {#if !etaSel}
  <label><span>Oțel</span>
    <select value={fastener.f_u} onchange={(e) => (fastener.f_u = Number(e.currentTarget.value))}>
      {#each STEEL_GRADES as g}<option value={g.f_u}>{g.label}</option>{/each}
      {#if !STEEL_GRADES.some((g) => g.f_u === fastener.f_u)}<option value={fastener.f_u}>fu {fastener.f_u}</option>{/if}
    </select>
  </label>
  {/if}
  {#if nail || fastener.kind === "screw"}
    <label class="inline"><input type="checkbox" bind:checked={fastener.predrilled} /> Găuri pregătite</label>
    <label><span>Diametrul capului [mm] (gol = 2d)</span><input type="number" step="0.5" min="0" value={fastener.head_d ?? ""} oninput={(e) => (fastener.head_d = num(e.currentTarget.value))} /></label>
  {/if}
  {#if fastener.kind === "nail_ring"}
    <label><span>f<sub>ax,k</sub> [N/mm²] (producător)</span><input type="number" step="0.1" min="0" value={fastener.f_ax_k ?? ""} oninput={(e) => (fastener.f_ax_k = num(e.currentTarget.value))} /></label>
    <label><span>f<sub>head,k</sub> [N/mm²] (producător)</span><input type="number" step="0.1" min="0" value={fastener.f_head_k ?? ""} oninput={(e) => (fastener.f_head_k = num(e.currentTarget.value))} /></label>
  {/if}
  {#if fastener.kind === "screw"}
    {#if !etaSel}<label><span>d<sub>1</sub> miez [mm] (gol = 0,65d)</span><input type="number" step="0.1" min="0" value={fastener.d_core ?? ""} oninput={(e) => (fastener.d_core = num(e.currentTarget.value))} /></label>{/if}
    <label><span>Lungime filetată [mm]</span><input type="number" step="5" min="0" value={fastener.thread_length ?? ""} oninput={(e) => (fastener.thread_length = num(e.currentTarget.value))} /></label>
  {/if}
  {#if fastener.kind === "bolt"}
    <label><span>Șaibă Ø [mm] (gol = 3d)</span><input type="number" step="1" min="0" value={fastener.washer_d ?? ""} oninput={(e) => (fastener.washer_d = num(e.currentTarget.value))} /></label>
  {/if}
</div>
