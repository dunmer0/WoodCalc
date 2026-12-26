<script lang="ts">
  // Comparația de variante: interax × clasă de lemn × secțiuni, cu utilizarea și volumul alături.
  import { onDestroy, untrack } from "svelte";
  import Modal from "../ui/Modal.svelte";
  import SizeLists from "./SizeLists.svelte";
  import Hint from "../ui/Hint.svelte";
  import { listMaterials } from "../api";
  import { store } from "../project.svelte";
  import { applyVariant, designKey, designModel, designName, designSummary, followsTemplate, loadPrefs, parseList, parseSection, perArea, POST_NOTE, runVariant, savePrefs, sectionsOf, spacingOf, VOLUME_UNIT, type Design, type DesignSummary, type Variant } from "./sizing";
  import { fmtNum, pct, utilClass, type MaterialEntry } from "../types";

  let { open = $bindable(), design, onapply }: { open: boolean; design: Design; onapply: () => void } = $props();

  const p = $derived(store.project);
  let prefs = $state(loadPrefs());
  let now = $state.raw<DesignSummary | null>(null);
  let materials: MaterialEntry[] = $state([]);
  let rows: Variant[] = $state([]);
  let spacings = $state("");
  let classes: string[] = $state([]);
  let auto = $state(true);
  let sameWidth = $state(untrack(() => design.kind === "truss"));
  let canSpace = $state(false);
  let error = $state("");
  let progress = $state<{ done: number; all: number } | null>(null);
  let stop = false;
  /** „0,625”, „0,9” */
  const short = (x: number) => x.toLocaleString("ro-RO", { maximumFractionDigits: 3 });
  let old = $state(false);

  const spacing = $derived(spacingOf(design));
  const keys = $derived(now?.slots.map((s) => s.key) ?? []);
  const id = untrack(() => design.state.id);
  onDestroy(() => (stop = true));

  untrack(async () => {
    try {
      const sp = spacingOf(design);
      spacings = sp === null ? "" : short(sp);
      materials = await listMaterials();
      now = await designSummary(designModel(p, design));
      canSpace = design.kind === "structure" ? await followsTemplate(p, design.state) : sp !== null;
      const saved = p.variants?.[id];
      if (saved) {
        rows = JSON.parse(JSON.stringify(saved.rows));
        old = saved.key !== designKey(p, design);
      }
    } catch (e) {
      error = String(e);
    }
  });

  function keep() {
    (p.variants ??= {})[id] = { key: designKey(p, design), rows: JSON.parse(JSON.stringify(rows)) };
  }
  const options = () => ({ target: prefs.target, solid: $state.snapshot(prefs.solid), glulam: $state.snapshot(prefs.glulam), rules: [], same_width: sameWidth, joints: false });

  /** Calculează pe rând variantele date; se poate opri. */
  async function compute(list: Variant[]) {
    error = "";
    stop = false;
    progress = { done: 0, all: list.length };
    for (const v of list) {
      if (stop) break;
      const r = await runVariant(p, design, $state.snapshot(v) as Variant, keys, options());
      const i = rows.findIndex((x) => x.id === v.id);
      if (i >= 0) rows[i] = r;
      progress = { done: progress.done + 1, all: list.length };
    }
    progress = null;
    if (!stop) old = false;
    rows = rows.filter((r) => r.summary || r.error);
    keep();
  }

  async function generate() {
    savePrefs(prefs);
    const ss: (number | null)[] = canSpace ? parseList(spacings) : [null];
    const ms: (string | null)[] = classes.length ? [...classes] : [null];
    if (!ss.length) { error = "Scrie cel puțin un interax."; return; }
    if (ss.length * ms.length > 40) { error = "Sunt peste 40 de variante; alege mai puține interaxuri sau clase."; return; }
    rows = ms.flatMap((material) => ss.map((s): Variant => ({
      id: crypto.randomUUID(), spacing: s, material, sections: null, auto, target: prefs.target, summary: null, failed: [], error: "",
    })));
    await compute(rows);
  }

  /** O variantă nouă, pornind de la elementul de acum sau de la alta, cu secțiunile scrise de mână. */
  async function copy(from: Variant | null) {
    const v: Variant = {
      id: crypto.randomUUID(), spacing: from?.spacing ?? null, material: from?.material ?? null,
      sections: from?.sections ? JSON.parse(JSON.stringify(from.sections)) : now ? sectionsOf(now) : null,
      auto: false, target: prefs.target, summary: null, failed: [], error: "",
    };
    rows.push(v);
    await compute([v]);
  }
  async function edit(v: Variant, key: string, input: HTMLInputElement) {
    const s = parseSection(input.value);
    const cur = v.sections?.[key];
    if (!s) { input.value = cur ? `${cur.b}×${cur.h}` : ""; return; }
    v.sections = { ...(v.sections ?? {}), [key]: s };
    v.auto = false;
    await compute([v]);
  }
  const remove = (v: Variant) => { rows = rows.filter((x) => x.id !== v.id); keep(); };

  async function apply(v: Variant) {
    if (!v.summary) return;
    onapply();
    try {
      await applyVariant(p, design, $state.snapshot(v) as Variant, keys);
      keep();
      open = false;
    } catch (e) {
      error = String(e);
    }
  }

  /** Cea mai mică cantitate pe m² (sau totală) dintre variantele care trec. */
  const amount = (s: DesignSummary | null) => (s ? (perArea(s) ?? s.volume) : null);
  const best = $derived.by(() => {
    const ok = rows.filter((r) => r.summary && r.summary.max_utilization <= 1 + 1e-9 && amount(r.summary) !== null);
    return ok.length > 1 ? ok.reduce((a, b) => (amount(b.summary)! < amount(a.summary)! - 1e-9 ? b : a)).id : null;
  });
  const toggle = (m: string) => { classes = classes.includes(m) ? classes.filter((x) => x !== m) : [...classes, m]; };
  const COMMON = ["C24", "C30", "GL24h", "GL28h"];
  const shownMaterials = $derived([...new Set([...(now?.slots.map((s) => s.material) ?? []), ...COMMON])].filter((id) => materials.some((m) => m.id === id)));
  let more = $state("");
</script>

<Modal bind:open title="Variante: {designName(design)}" width={1180}>
  <div class="body">
    <div class="row">
      <label><span>Interaxuri [m]</span>
        <input class="spacings" bind:value={spacings} disabled={!canSpace} placeholder="0,6 0,7 0,8" />
      </label>
      <div>
        <span class="small muted">Clase de lemn (nimic bifat = cele de acum)</span>
        <div class="classes">
          {#each [...new Set([...shownMaterials, ...classes])] as m}
            <label class="inline"><input type="checkbox" checked={classes.includes(m)} onchange={() => toggle(m)} /> {m}</label>
          {/each}
          <select aria-label="Altă clasă" bind:value={more} onchange={() => { if (more && !classes.includes(more)) classes = [...classes, more]; more = ""; }}>
            <option value="">altă clasă…</option>
            {#each materials as m}<option value={m.id}>{m.name}</option>{/each}
          </select>
        </div>
      </div>
    </div>
    <div class="row">
      <label class="inline"><input type="checkbox" bind:checked={auto} /> alege secțiunile, cu utilizarea maximă</label>
      <input class="target" type="number" min="10" max="100" step="5" aria-label="Utilizare maximă [%]" disabled={!auto} value={Math.round(prefs.target * 100)} onchange={(e) => { prefs.target = Math.min(1, Math.max(0.1, Number(e.currentTarget.value) / 100 || 0.85)); e.currentTarget.value = String(Math.round(prefs.target * 100)); }} />
      <span class="unit">%</span>
      <label class="inline"><input type="checkbox" bind:checked={sameWidth} disabled={!auto} /> aceeași lățime b la toate piesele</label>
      <span class="grow"></span>
      {#if progress}
        <span class="muted small" role="status">{progress.done} din {progress.all}</span>
        <button class="outline" onclick={() => (stop = true)}>Oprește</button>
      {:else}
        <button class="dark" onclick={generate} disabled={!now}>Compară</button>
      {/if}
    </div>
    <SizeLists bind:prefs />
    {#if now && !canSpace}
      <p class="muted small">{design.kind === "structure" ? "Interaxul se poate varia doar la structurile făcute din șablon și neschimbate după aceea (garaj, carport, terasă, mansardă). Aici poți compara clase și secțiuni." : "Elementul nu are un interax uniform; poți compara clase și secțiuni."}</p>
    {/if}
    {#if design.kind === "structure"}<p class="muted small">{POST_NOTE}</p>{/if}
    {#if error}<p class="bad" role="alert">{error}</p>{/if}
    {#if old}<p class="warn">Elementul sau încărcările s-au schimbat de la ultima comparație. <button class="link small" disabled={!!progress} onclick={() => compute([...rows])}>Recalculează variantele</button></p>{/if}

    {#if now}
      <div class="scroll">
        <table class="variants small">
          <thead>
            <tr>
              <th></th>{#if spacing !== null}<th>Interax</th>{/if}<th>Clasa</th>
              {#each now.slots as s}<th>{s.label}</th>{/each}
              <th>Utilizare piese</th>{#if now.other_utilization !== null}<th>Îmbinări</th>{/if}<th>{VOLUME_UNIT[now.scope]}</th>{#if now.area}<th>m³/m²</th>{/if}<th></th>
            </tr>
          </thead>
          <tbody>
            <tr class="current">
              <td>Acum</td>{#if spacing !== null}<td class="mono">{short(spacing)}</td>{/if}
              <td class="mono">{[...new Set(now.slots.map((s) => s.material))].join(", ")}</td>
              {#each now.slots as s}<td class="mono">{s.b}×{s.h} <span class={utilClass(s.utilization)}>{pct(s.utilization)}</span></td>{/each}
              <td class="mono {utilClass(now.members_utilization)}">{pct(now.members_utilization)}</td>
              {#if now.other_utilization !== null}<td class="mono {utilClass(now.other_utilization)}">{pct(now.other_utilization)}</td>{/if}
              <td class="mono">{now.volume === null ? "–" : fmtNum(now.volume, 3)}</td>
              {#if now.area}<td class="mono">{perArea(now) === null ? "–" : fmtNum(perArea(now)!, 4)}</td>{/if}
              <td><button class="link small" disabled={!!progress} onclick={() => copy(null)}>copie de modificat</button></td>
            </tr>
            {#each rows as v, k (v.id)}
              {@const s = v.summary}
              <tr class:best={best === v.id}>
                <td>V{k + 1}{#if best === v.id}<span class="tag">cel mai puțin lemn</span>{/if}</td>
                {#if spacing !== null}<td class="mono">{short(v.spacing ?? spacing)}</td>{/if}
                <td class="mono">{v.material ?? [...new Set(now.slots.map((x) => x.material))].join(", ")}</td>
                {#each now.slots as slot}
                  {@const c = s?.slots.find((x) => x.key === slot.key)}
                  <td class="mono cell">
                    {#if c}
                      <input aria-label="{slot.label}, varianta {k + 1}" value="{c.b}×{c.h}" disabled={!!progress} onchange={(e) => edit(v, slot.key, e.currentTarget)} />
                      <span class={utilClass(c.utilization)}>{pct(c.utilization)}</span>
                    {:else}…{/if}
                  </td>
                {/each}
                {#if s}
                  <td class="mono {utilClass(s.members_utilization)}">{pct(s.members_utilization)}{#if v.failed.length}<span class="bad" title="Nicio secțiune din listă nu ajunge sub prag la: {v.failed.join(', ')}"> !</span>{/if}</td>
                  {#if now.other_utilization !== null}<td class="mono {utilClass(s.other_utilization ?? 0)}">{pct(s.other_utilization ?? 0)}</td>{/if}
                  <td class="mono">{s.volume === null ? "–" : fmtNum(s.volume, 3)}</td>
                  {#if now.area}<td class="mono">{perArea(s) === null ? "–" : fmtNum(perArea(s)!, 4)}</td>{/if}
                  <td class="acts">
                    <button class="link small" disabled={!!progress} onclick={() => apply(v)}>aplică</button>
                    <button class="link small" disabled={!!progress} onclick={() => copy(v)}>copie</button>
                    <button class="small ghost" aria-label="Șterge varianta {k + 1}" disabled={!!progress} onclick={() => remove(v)}>✕</button>
                  </td>
                {:else}
                  <td colspan="4" class="bad">{v.error}</td><td><button class="small ghost" aria-label="Șterge varianta {k + 1}" onclick={() => remove(v)}>✕</button></td>
                {/if}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else if !error}<p class="muted">Se calculează…</p>{/if}
    <Hint>Secțiunile din tabel se pot scrie direct (de ex. 80×180); varianta se recalculează. {now?.scope === "total" ? "Volumul e al întregii structuri, pe axe, fără pierderi la debitare." : "Volumul e pe bucată sau pe fâșie, așa că între interaxuri diferite se compară coloana m³/m²."} Variantele se salvează în proiect.</Hint>
  </div>
</Modal>

<style>
  .body { display: flex; flex-direction: column; gap: 8px; }
  .row { display: flex; gap: 14px; align-items: end; flex-wrap: wrap; }
  .row > .inline, .row > .target { align-self: center; }
  .spacings { width: 200px; }
  .classes { display: flex; gap: 12px; align-items: center; flex-wrap: wrap; min-height: 34px; }
  .classes select { width: auto; }
  .target { width: 70px; }
  .unit { align-self: center; margin-left: -8px; }
  .grow { flex: 1; }
  .scroll { overflow-x: auto; }
  .variants { border-collapse: collapse; width: 100%; }
  .variants th { text-align: left; font-weight: 600; color: var(--muted); vertical-align: bottom; }
  .variants th, .variants td { padding: 4px 8px; border-bottom: 1px solid var(--soft); white-space: nowrap; }
  .variants th { white-space: normal; }
  .current td { background: var(--panel); }
  .best td { background: #eef6f0; }
  .cell input { width: 74px; padding: 3px 5px; min-height: 0; }
  .tag { font-size: 10px; font-weight: 700; color: var(--ok); margin-left: 6px; }
  p { margin: 2px 0; }
</style>
