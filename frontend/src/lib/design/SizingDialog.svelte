<script lang="ts">
  // Alegerea automată a secțiunilor: prag, regulile pieselor, rezultatul față de acum.
  import { untrack } from "svelte";
  import Modal from "../ui/Modal.svelte";
  import SizeLists from "./SizeLists.svelte";
  import Hint from "../ui/Hint.svelte";
  import { store } from "../project.svelte";
  import { designModel, designName, designSummary, loadPrefs, POST_NOTE, savePrefs, sectionsOf, setJoints, setSections, SIZE_MODES, sizeDesign, VOLUME_UNIT, type Design, type DesignSummary, type SizingResult, type SlotRule } from "./sizing";
  import { fmtNum, pct, utilClass } from "../types";

  let { open = $bindable(), design, onapply }: { open: boolean; design: Design; onapply: () => void } = $props();

  const p = $derived(store.project);
  let prefs = $state(loadPrefs());
  let now = $state.raw<DesignSummary | null>(null);
  let rules: SlotRule[] = $state([]);
  let sameWidth = $state(untrack(() => design.kind === "truss"));
  let withJoints = $state(true);
  const hasJoints = $derived(design.kind === "roof" || design.kind === "wall");
  let result = $state.raw<SizingResult | null>(null);
  let busy = $state(false);
  let error = $state("");

  // starea de acum, la deschidere
  untrack(async () => {
    try {
      now = await designSummary(designModel(p, design));
      rules = now.slots.map((s) => ({ key: s.key, mode: s.mode, b_min: null }));
    } catch (e) {
      error = String(e);
    }
  });

  async function run() {
    busy = true;
    error = "";
    result = null;
    savePrefs(prefs);
    try {
      const num = (x: unknown) => (typeof x === "number" && x > 0 ? x : null);
      result = await sizeDesign(designModel(p, design), {
        target: prefs.target, solid: $state.snapshot(prefs.solid), glulam: $state.snapshot(prefs.glulam),
        rules: $state.snapshot(rules).map((r) => ({ ...r, b_min: num(r.b_min) })), same_width: sameWidth, joints: withJoints,
      });
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
  function apply() {
    if (!result) return;
    onapply();
    setSections(design, sectionsOf(result.after));
    setJoints(design, result.joints);
    open = false;
  }
  // un rezultat calculat cu alte setări nu mai e valabil
  const stale = () => { result = null; };

  const shown = $derived(result?.before ?? now);
  const joints = $derived(result?.after.other_utilization ?? 0);
  const jointsChanged = $derived(!!result && result.joints.some((j) => j.after !== j.before));
  const changed = $derived(jointsChanged || (!!result && result.after.slots.some((s, k) => s.b !== result!.before.slots[k].b || s.h !== result!.before.slots[k].h)));
  const saving = $derived(result?.before.volume && result.after.volume !== null ? result.after.volume / result.before.volume - 1 : null);
  const dims = (s: { pieces: number; b: number; h: number }) => `${s.pieces > 1 ? `${s.pieces}× ` : ""}${s.b}×${s.h}`;
</script>

<Modal bind:open title="Dimensionează: {designName(design)}" width={860}>
  <div class="body">
    <div class="row">
      <label class="target"><span>Utilizare maximă [%]</span>
        <input type="number" min="10" max="100" step="5" value={Math.round(prefs.target * 100)} onchange={(e) => { prefs.target = Math.min(1, Math.max(0.1, Number(e.currentTarget.value) / 100 || 0.85)); e.currentTarget.value = String(Math.round(prefs.target * 100)); stale(); }} />
      </label>
      <label class="inline"><input type="checkbox" bind:checked={sameWidth} onchange={stale} /> aceeași lățime b la toate piesele{design.kind === "truss" ? " (plăci pe fețe)" : ""}</label>
      {#if hasJoints}<label class="inline"><input type="checkbox" bind:checked={withJoints} onchange={stale} /> alege și tijele îmbinărilor</label>{/if}
      <button class="dark" onclick={run} disabled={busy || !now}>{busy ? "Se caută…" : "Caută secțiunile"}</button>
    </div>
    <div onchange={stale}><SizeLists bind:prefs /></div>

    {#if error}<p class="bad" role="alert">{error}</p>{/if}
    {#if !shown && !error}<p class="muted">Se calculează…</p>{/if}
    {#if shown}
      <table class="sizes small">
        <thead><tr><th>Piesa</th><th>Clasa</th><th>Ce se schimbă</th><th>b minim</th><th>Acum</th><th>Utilizare</th>{#if result}<th>Ales</th><th>Utilizare</th>{/if}</tr></thead>
        <tbody>
          {#each shown.slots as s, k (s.key)}
            {@const a = result?.after.slots[k]}
            <tr>
              <td>{s.label}</td>
              <td class="mono">{s.material}</td>
              <td>{#if rules[k]}<select aria-label="Ce se schimbă la {s.label}" bind:value={rules[k].mode} onchange={stale}>{#each SIZE_MODES as m}<option value={m.id}>{m.label}</option>{/each}</select>{/if}</td>
              <td>{#if rules[k]}<input class="bmin" type="number" min="0" step="10" placeholder="–" aria-label="b minim la {s.label}" disabled={rules[k].mode === "fixed" || rules[k].mode === "keep_b"} bind:value={rules[k].b_min} onchange={stale} />{/if}</td>
              <td class="mono">{dims(s)}</td>
              <td class="mono {utilClass(s.utilization)}">{pct(s.utilization)}</td>
              {#if a}
                <td class="mono" class:new={a.b !== s.b || a.h !== s.h}>{dims(a)}</td>
                <td class="mono {utilClass(a.utilization)}">{pct(a.utilization)}</td>
              {/if}
            </tr>
          {/each}
        </tbody>
        <tfoot>
          <tr>
            <td colspan="4">Lemn{shown.volume === null ? "" : `, ${VOLUME_UNIT[shown.scope]}`}</td>
            <td class="mono">{shown.volume === null ? "–" : fmtNum(shown.volume, 3)}</td>
            <td></td>
            {#if result}
              <td class="mono"><strong>{result.after.volume === null ? "–" : fmtNum(result.after.volume, 3)}</strong></td>
              <td class="mono">{saving === null ? "" : `${saving > 0 ? "+" : ""}${Math.round(saving * 100)}%`}</td>
            {/if}
          </tr>
        </tfoot>
      </table>
    {/if}

    {#if result?.joints.length}
      <table class="sizes small">
        <thead><tr><th>Îmbinarea</th><th>Tije acum</th><th>Utilizare cu secțiunile noi</th><th>Ales</th><th>Utilizare</th></tr></thead>
        <tbody>
          {#each result.joints as j (j.key)}
            <tr>
              <td>{j.label}</td>
              <td class="mono">{j.rows} × {j.before}</td>
              <td class="mono {utilClass(j.utilization_before)}">{pct(j.utilization_before)}</td>
              <td class="mono" class:new={j.after !== j.before}>{j.rows} × {j.after}</td>
              <td class="mono {utilClass(j.utilization_after)}">{pct(j.utilization_after)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      {#if result.joints.some((j) => j.failed)}<p class="bad">Nu ajung nici 10 tije pe rând la: {result.joints.filter((j) => j.failed).map((j) => j.label).join(", ")}. Alege o tijă mai groasă sau mai multe rânduri în datele îmbinării.</p>{/if}
    {/if}
    {#if result}
      {#if result.failed.length}<p class="bad">Nicio secțiune din listă nu ajunge sub {pct(prefs.target)} la: {result.failed.join(", ")}. Adaugă dimensiuni mai mari sau schimbă regula piesei.</p>{/if}
      {#if joints > 1 + 1e-9}<p class="bad">Rămân verificări care nu țin de secțiuni la {pct(joints)} (distanțe minime între tije, ancore, reguli de alcătuire). Dimensionarea nu le schimbă.</p>
      {:else if joints > prefs.target && !result.joints.length}<p class="warn">Îmbinările ajung la {pct(joints)}, peste prag.</p>{/if}
      {#if result.truncated}<p class="warn">Căutarea s-a oprit la limita de calcule; pot exista secțiuni și mai mici.</p>{/if}
      {#if design.kind === "structure" && design.state.spec.source}<p class="warn">Structura e legată de o șarpantă sau fermă. După aplicare contează ca modificată în 3D și nu se mai reface singură.</p>{/if}
      {#if !changed && !result.failed.length}<p class="ok">Secțiunile{result.joints.length ? " și tijele" : ""} de acum sunt deja cele mai mici care trec.</p>{/if}
    {/if}
    {#if design.kind === "structure"}<p class="muted small">{POST_NOTE}</p>{/if}
    <Hint>Fiecare încercare rulează calculul complet (SLU, SLS, vibrații unde e cazul). Criteriul e aria secțiunii, piesă cu piesă; h/b cel mult 5. La șarpante și la pereții cu diagonale, după secțiuni se alege și numărul de tije pe rând al îmbinărilor (clești, eclise, petrecere, coamă, capetele diagonalelor): cel mai mic la care capacitatea trece, cu tija, rândurile și distanțele date. Nodurile fermelor se dimensionează singure la fiecare calcul; îmbinările din lista „Îmbinări” nu se ating. La piesele de tip talpă (culcate) și la panourile PAECO secțiunea rămâne neschimbată, dacă nu alegi altceva.</Hint>
  </div>
  <div class="actions">
    <button class="outline" onclick={() => (open = false)}>Închide</button>
    <button class="dark" onclick={apply} disabled={!result || !changed}>{result?.joints.length ? "Aplică secțiunile și tijele" : "Aplică secțiunile"}</button>
  </div>
</Modal>

<style>
  .body { display: flex; flex-direction: column; gap: 8px; }
  .row { display: flex; gap: 16px; align-items: end; flex-wrap: wrap; }
  .target input { width: 90px; }
  .sizes { border-collapse: collapse; width: 100%; }
  .sizes th { text-align: left; font-weight: 600; color: var(--muted); }
  .sizes th, .sizes td { padding: 4px 8px; border-bottom: 1px solid var(--soft); }
  .sizes tfoot td { border-bottom: 0; }
  .bmin { width: 64px; }
  .new { font-weight: 700; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  p { margin: 2px 0; }
</style>
