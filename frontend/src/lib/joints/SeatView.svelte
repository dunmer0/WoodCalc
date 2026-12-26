<script lang="ts">
  // Căpriorul așezat pe pană: secțiunea la scară, verificările EC5 pe combinații și datele.
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import FastenerForm from "./FastenerForm.svelte";
  import Hint from "../ui/Hint.svelte";
  import SeatSketch from "./SeatSketch.svelte";
  import { analyzeSeat, NO_FORCES, SEAT_ANCHORS, SEAT_POSITIONS, seatText, sizeSeat, type SeatForces, type SeatReport, type SeatState } from "./seat";
  import { nodeList } from "../structure/structureJoints";
  import { select, store } from "../project.svelte";
  import { DURATIONS, fmtNum, pct, utilClass, type Action, type MaterialEntry } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();
  const p = $derived(store.project);
  const js = $derived(store.project.joints[store.view.index]);
  const ss = $derived(js?.seat);
  const actionList = $derived(ss?.actions ?? p.actions);
  let report = $state<SeatReport | null>(null);
  let error = $state("");
  let busy = $state(false);
  let tab: "results" | "data" = $state("results");
  let caseIdx = $state<number | null>(null);

  /** Datele calculului, după felul în care sunt date eforturile */
  const inputs = (own: boolean): [SeatState, Action[]] => {
    const n = $state.snapshot(ss!) as SeatState;
    return own ? [{ ...n, direct: [] }, $state.snapshot(actionList) as Action[]] : [{ ...n, forces: [], others: [] }, []];
  };

  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  $effect(() => {
    if (!ss) return;
    const key = JSON.stringify([js.id, ss.spec, ss.forces, ss.others, ss.direct, js.mode, actionList]);
    if (key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      lastKey = key;
      const cur = js;
      try {
        const r = await analyzeSeat(...inputs(cur.mode === "actions"));
        if (lastKey !== key) return; // a pornit între timp un calcul mai nou
        report = r;
        cur.lastUtil = r.max_utilization;
        error = "";
        if (caseIdx !== null && caseIdx >= r.cases.length) caseIdx = null;
      } catch (e) {
        report = null;
        error = String(e);
      }
    }, 200);
  });

  async function size() {
    busy = true;
    const cur = js;
    try {
      cur.seat!.spec = await sizeSeat(...inputs(cur.mode === "actions"));
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  const shown = $derived(report ? caseIdx ?? report.governing : null);
  const groups = $derived.by(() => {
    if (!report) return [];
    const out = [{ title: "Alcătuire", checks: report.layout }];
    const c = shown !== null ? report.cases[shown] : undefined;
    if (c) out.push({ title: c.name, checks: c.checks });
    return out;
  });
  const src3d = $derived(js?.from3d ? (p.structures ?? []).findIndex((x) => x.id === js.from3d!.structure) : -1);
  const FORCES: { id: keyof SeatForces; label: string; only?: "ridge" | "over" }[] = [
    { id: "fv", label: "Fv, apasă" }, { id: "fh", label: "Fh, spre streașină" }, { id: "fl", label: "Fl, în lungul penei" },
    { id: "fh_mate", label: "Fh al perechii", only: "ridge" },
    { id: "n", label: "N căprior", only: "over" }, { id: "v1", label: "V jos", only: "over" }, { id: "v2", label: "V sus", only: "over" }, { id: "m", label: "M pe reazem [kNm]", only: "over" },
  ];
  const cols = $derived(FORCES.filter((f) => !f.only || f.only === ss?.spec.position));
  function setForce(i: number, id: keyof SeatForces, v: number) {
    while (ss!.forces.length <= i) ss!.forces.push({ ...NO_FORCES });
    ss!.forces[i][id] = v;
  }
</script>

{#if js && ss}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{js.name}</h1>
      <span class="muted">{seatText(ss.spec)}</span>
    </div>
    {#if js.from3d}
      <div class="from3d small">
        {#if src3d >= 0}
          Din structura 3D „{p.structures?.[src3d]?.spec.name ?? ""}”, {#if js.from3d.cover}{js.from3d.cover.places.length} {js.from3d.cover.places.length === 1 ? "reazem" : "reazeme identice"}, în nodurile {nodeList(js.from3d.cover.places)}.{:else}nodul {js.from3d.node + 1}.{/if}
          <button class="small outline" onclick={() => select("structure", src3d)}>↩ Deschide structura</button>
        {:else}<span class="muted">Structura 3D din care vine îmbinarea a fost ștearsă.</span>{/if}
      </div>
    {/if}
    <div role="tablist" class="tabs">
      <button role="tab" aria-selected={tab === "results"} class:active={tab === "results"} onclick={() => (tab = "results")}>Rezultate</button>
      <button role="tab" aria-selected={tab === "data"} class:active={tab === "data"} onclick={() => (tab = "data")}>Date</button>
    </div>
    {#if error}<p class="bad">{error}</p>{/if}
    {#if report}
      <section class="panel">
        <SeatSketch spec={ss.spec} geometry={report.geometry} />
        <p class="muted small">Roșu: suprafața de rezemare. {ss.spec.position === "ridge" ? "Punctat: căpriorul pereche; șuruburile celor doi se bat decalat." : ""}</p>
      </section>
    {/if}

    {#if tab === "results"}
      {#if report}
        <section class="panel">
          <h3>Ipoteze</h3>
          <div class="scroll">
            <table class="small">
              <thead><tr><th>Ipoteza</th><th>F<sub>v</sub> [kN]</th><th>F<sub>h</sub> [kN]</th><th>Contact [kN]</th><th>Lateral / șurub [kN]</th><th>Smulgere / șurub [kN]</th><th>Utilizare</th></tr></thead>
              <tbody>
                {#each report.cases as c, i}
                  <tr class:sel={shown === i}>
                    <td><button class="link" onclick={() => (caseIdx = i)}>{c.name}</button>{i === report.governing ? " (determinantă)" : ""}</td>
                    <td class="mono">{fmtNum(c.fv)}</td><td class="mono">{fmtNum(c.fh)}</td>
                    <td class="mono">{fmtNum(c.contact)}</td><td class="mono">{fmtNum(c.lateral)}</td><td class="mono">{fmtNum(c.axial)}</td>
                    <td class="mono {utilClass(c.max_utilization)}">{pct(c.max_utilization)}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
          {#each [...(ss.notes ?? []), ...report.notes] as n}<p class="muted small">{n}</p>{/each}
        </section>
      {/if}
    {:else}
      <section class="panel form">
        <div class="grid">
          <label><span>Unde stă căpriorul</span><select bind:value={ss.spec.position}>{#each SEAT_POSITIONS as x}<option value={x.id}>{x.label}</option>{/each}</select></label>
          <label><span>Panta [°]</span><input type="number" min="0" max="60" step="1" bind:value={ss.spec.slope_deg} /></label>
          <label><span>Căprior: material</span><select bind:value={ss.spec.rafter.material}>{#each materials as mt}<option value={mt.id}>{mt.name}</option>{/each}</select></label>
          <label><span>Căprior b [mm]</span><input type="number" step="10" bind:value={ss.spec.rafter.b} /></label>
          <label><span>Căprior h [mm]</span><input type="number" step="10" bind:value={ss.spec.rafter.h} /></label>
          <label><span>Pană: material</span><select bind:value={ss.spec.purlin.material}>{#each materials as mt}<option value={mt.id}>{mt.name}</option>{/each}</select></label>
          <label><span>Pană b [mm]</span><input type="number" step="10" bind:value={ss.spec.purlin.b} /></label>
          <label><span>Pană h [mm]</span><input type="number" step="10" bind:value={ss.spec.purlin.h} /></label>
          <label><span>Adâncimea crestăturii t [mm]</span><input type="number" min="0" step="5" bind:value={ss.spec.depth} /></label>
          {#if ss.spec.position === "eave" || ss.spec.position === "top"}
            <label><span>Căpriorul trece de axa penei cu [mm]</span><input type="number" step="10" bind:value={ss.spec.tail} /></label>
          {/if}
          <label><span>k<sub>c,90</sub> al penei</span><input type="number" min="1" max="1.75" step="0.25" bind:value={ss.spec.k_c90} /></label>
          <label><span>Clasa de serviciu</span><select bind:value={ss.spec.service_class}><option>SC1</option><option>SC2</option><option>SC3</option></select></label>
        </div>
        <h3>Șuruburi</h3>
        <button class="small primary size" disabled={busy} onclick={size}>{busy ? "Aleg șurubul…" : "Alege șurubul după eforturi"}</button>
        <FastenerForm bind:fastener={ss.spec.fastener} kinds={["screw"]} />
        <div class="grid">
          <label><span>Șuruburi pe căprior</span><input type="number" min="1" max="4" step="1" bind:value={ss.spec.count} /></label>
          {#if ss.spec.count > 1}<label><span>Distanța dintre ele a<sub>2</sub> [mm]</span><input type="number" step="5" bind:value={ss.spec.a2} /></label>{/if}
          <label><span>Înclinarea față de verticală [°]</span><input type="number" min="0" max="60" step="5" bind:value={ss.spec.tilt_deg} /></label>
          <label><span>Intră în pană la [mm] de axa ei</span><input type="number" step="5" bind:value={ss.spec.screw_u} /></label>
        </div>
        <h3>Plăcuțe-ancoră pană-căprior</h3>
        <div class="grid">
          <label><span>Câte una pe fiecare față a căpriorului</span><select value={ss.spec.anchor?.model ?? ""} onchange={(e) => (ss!.spec.anchor = structuredClone(SEAT_ANCHORS.find((a) => a.model === e.currentTarget.value)) ?? null)}>
            <option value="">fără</option>
            {#each SEAT_ANCHORS as a}<option value={a.model}>{a.model} · {a.nails} cuie 4×40 pe plăcuță</option>{/each}
          </select></label>
        </div>
        {#if ss.spec.anchor}<p class="muted small">Plăcuțele duc ridicarea din vânt, cu valorile din {ss.spec.anchor.eta}. Agrementul nu dă capacitate pe orizontală, deci crestătura și șurubul rămân: șurubul duce împingerea căpriorului.</p>{/if}
        <Hint>Căpriorul apasă pe pană prin crestătură; șuruburile duc împingerea și ridicarea din vânt, fără aportul frecării. Se verifică strivirea penei și a căpriorului, șurubul la forfecare, smulgere și ambele, distanțele lui, despicarea penei și căpriorul slăbit de crestătură. Înclinarea egală cu panta înseamnă șurub perpendicular pe căprior.</Hint>
        <div class="grid">
          <label><span>Eforturi</span><select bind:value={js.mode}><option value="actions">pe acțiuni (combinate CR 0)</option><option value="direct">ipoteze date direct</option></select></label>
        </div>
        <div class="scroll">
          {#if js.mode === "actions"}
            <table class="small">
              <thead><tr><th>Acțiunea</th>{#each cols as c}<th>{c.label}</th>{/each}</tr></thead>
              <tbody>
                {#each actionList as a, i}
                  <tr><td>{a.name}</td>{#each cols as c}<td><input class="num" type="number" step="0.1" value={Math.round((ss.forces[i]?.[c.id] ?? 0) * 1000) / 1000} onchange={(e) => setForce(i, c.id, Number(e.currentTarget.value))} /></td>{/each}</tr>
                {/each}
              </tbody>
            </table>
            {#if ss.others.length}<p class="muted small">Tabelul e pentru primul reazem. La calcul intră și eforturile celorlalte ({ss.others.length} {ss.others.length === 1 ? "set diferit" : "seturi diferite"}), luate din structura 3D.</p>{/if}
          {:else}
            <table class="small">
              <thead><tr><th>Ipoteza</th><th>Durata</th>{#each cols as c}<th>{c.label}</th>{/each}<th></th></tr></thead>
              <tbody>
                {#each ss.direct as c, i}
                  <tr>
                    <td><input bind:value={c.name} /></td>
                    <td><select bind:value={c.duration}>{#each DURATIONS as d}<option value={d.id}>{d.label}</option>{/each}</select></td>
                    {#each cols as f}<td><input class="num" type="number" step="0.1" bind:value={c[f.id]} /></td>{/each}
                    <td><button class="ghost small" aria-label="Șterge ipoteza" onclick={() => ss.direct.splice(i, 1)}>✕</button></td>
                  </tr>
                {/each}
              </tbody>
            </table>
            <button class="outline small" onclick={() => ss.direct.push({ ...NO_FORCES, name: `Ipoteza ${ss.direct.length + 1}`, duration: "short_term", fv: 4 })}>+ Ipoteză</button>
          {/if}
        </div>
      </section>
    {/if}
  </main>
  <ChecksPanel {groups} />
{/if}

<style>
  .from3d { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin: -4px 0 8px; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 8px; }
  .form { display: flex; flex-direction: column; gap: 10px; }
  .form h3 { margin: 0; }
  .size { align-self: flex-start; }
  .scroll { overflow-x: auto; }
</style>
