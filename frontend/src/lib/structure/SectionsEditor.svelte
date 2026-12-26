<script lang="ts">
  // Grupele de secțiuni ale unei structuri 3D: adaugă, editează, duplică, șterge (cu mutarea barelor).
  import Hint from "../ui/Hint.svelte";
  import FastenerForm from "../joints/FastenerForm.svelte";
  import FireForm from "../element/FireForm.svelte";
  import { onMount } from "svelte";
  import { steelProfiles, type SteelProfile } from "../building/building";
  import { defaultJoining, defaultPackFasteners, defaultSpacing, joinedOf, newMember, remapSections, spacedOf, STEEL_GRADES, type PackJoint, type SectionGroup, type SteelGrade, type StructureSpec } from "./structure3d";
  import { DEFLECTION_CATEGORIES, FIRE_FOUR, FIRE_THREE, pct, utilClass, type MaterialEntry } from "../types";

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
  // ---- profile de oțel ----
  const FAMILIES = ["IPE", "HEA", "HEB", "UPN", "UPE", "RHS", "SHS", "CHS"];
  let profiles = $state<SteelProfile[]>([]);
  onMount(() => { steelProfiles().then((x) => (profiles = x)).catch(() => {}); });
  /** Profilul ales: dreptunghiul care îl cuprinde ține locul secțiunii, pentru desen */
  function setProfile(g: SectionGroup, name: string) {
    const pr = profiles.find((x) => x[0] === name);
    g.steel = { profile: name, grade: g.steel?.grade ?? "S235" };
    if (pr) { g.member.section.h = pr[1]; g.member.section.b = pr[2]; }
  }
  /** Materialul: o clasă de lemn sau „oțel” */
  function setMaterial(g: SectionGroup, id: string) {
    if (id !== "steel") { g.steel = null; g.member.material = id; return; }
    g.pieces = 1; g.spacing = null; g.joined = null;
    // profilul cu înălțimea cea mai apropiată de a secțiunii de lemn
    const near = profiles.filter((x) => x[0].startsWith("IPE")).sort((a, b) => Math.abs(a[1] - g.member.section.h) - Math.abs(b[1] - g.member.section.h))[0];
    setProfile(g, near?.[0] ?? "IPE 200");
  }
  type Layout = "joined" | "glued" | "spaced";
  const layoutOf = (g: SectionGroup): Layout => (spacedOf(g) ? "spaced" : joinedOf(g) ? "joined" : "glued");
  function setLayout(g: SectionGroup, l: Layout) {
    g.spacing = l === "spaced" ? defaultSpacing(g) : null;
    g.joined = l === "joined" ? defaultJoining(g) : null;
  }
  function setPieces(g: SectionGroup, n: number) {
    const one = (g.pieces ?? 1) < 2;
    g.pieces = Math.max(1, Math.round(n || 1));
    if (g.pieces < 2) g.joined = null;
    else if (one && !g.spacing) g.joined = defaultJoining(g);
  }
  function setJoint(g: SectionGroup, joint: PackJoint) {
    g.spacing!.joint = joint;
    g.spacing!.fasteners = defaultPackFasteners(joint, g);
  }
  /** Regulile de alcătuire din C.3.1(2), spuse înainte de calcul */
  function layoutNote(g: SectionGroup): string {
    const s = g.spacing!, out: string[] = [];
    if ((g.pieces ?? 1) > 4) out.push("cel mult 4 piese");
    if (s.gap > 3 * g.member.section.b) out.push(`distanța cel mult 3·b = ${3 * g.member.section.b} mm`);
    if (s.pack < 1.5 * s.gap) out.push(`fururi de cel puțin 1,5 × distanța = ${Math.ceil(1.5 * s.gap)} mm`);
    if (s.joint === "nailed" && (s.fasteners?.per_row ?? 0) < 4) out.push("cel puțin 4 cuie pe rând");
    if (s.joint === "bolted" && (s.fasteners ? s.fasteners.rows * s.fasteners.per_row : 0) < 2) out.push("cel puțin 2 buloane");
    return out.length ? `EC5 C.3.1 cere: ${out.join("; ")}.` : "";
  }
  /** Stâlpii și barele libere ard pe toate fețele; grinzile cu o limită de săgeată au de regulă fața de sus acoperită */
  function setFire(g: SectionGroup, v: string) {
    if (!v) g.fire = null;
    else if (g.fire) g.fire.minutes = Number(v);
    else g.fire = { minutes: Number(v), exposure: { ...(g.sls ? FIRE_THREE : FIRE_FOUR) }, frequent_leading: true };
  }
  function duplicate(k: number) {
    const g = $state.snapshot(spec.sections[k]) as SectionGroup;
    spec.sections.splice(k + 1, 0, { ...structuredClone(g), name: `${g.name} (copie)` });
    remapSections(spec, (q) => (q > k ? q + 1 : q));
  }
  function remove(k: number) {
    if (spec.sections.length <= 1) return;
    const to = used(k) ? (moveTo[k] ?? (k === 0 ? 1 : 0)) : -1;
    spec.sections.splice(k, 1);
    remapSections(spec, (q) => { const n = q === k ? Math.max(to, k === 0 ? 1 : 0) : q; return n > k ? n - 1 : n; });
    moveTo = {};
  }
</script>

<div class="sections">
  <table>
    <thead>
      <tr><th>Nume</th><th>Material</th><th>Piese</th><th>Așezare</th><th>b [mm]</th><th>h [mm]</th><th>Cls.</th><th>Săgeată</th><th>Foc</th><th>Bare</th><th>Util.</th><th></th></tr>
    </thead>
    <tbody>
      {#each spec.sections as g, k (k)}
        {@const u = util(k)}
        <tr>
          <td><input class="name" bind:value={g.name} aria-label="Numele secțiunii" /></td>
          <td>
            <select value={g.steel ? "steel" : g.member.material} onchange={(e) => setMaterial(g, e.currentTarget.value)} aria-label="Materialul">
              <optgroup label="Lemn masiv (EN 338)">{#each materials.filter((m) => m.kind === "solid") as m}<option value={m.id}>{m.name}</option>{/each}</optgroup>
              <optgroup label="Lemn lamelat (EN 14080)">{#each materials.filter((m) => m.kind === "glulam") as m}<option value={m.id}>{m.name}</option>{/each}</optgroup>
              <optgroup label="LVL (EN 14374)">{#each materials.filter((m) => m.kind === "lvl") as m}<option value={m.id}>{m.name}</option>{/each}</optgroup>
              <optgroup label="Oțel (SR EN 1993-1-1)"><option value="steel">Profil de oțel</option></optgroup>
            </select>
          </td>
          {#if g.steel}
            <td colspan="4" class="steel">
              <select value={g.steel.profile} onchange={(e) => setProfile(g, e.currentTarget.value)} aria-label="Profilul">
                {#each FAMILIES as fam}<optgroup label={fam}>{#each profiles.filter((x) => x[0].startsWith(fam)) as pr}<option value={pr[0]}>{pr[0]}</option>{/each}</optgroup>{/each}
                {#if !profiles.some((x) => x[0] === g.steel?.profile)}<option value={g.steel.profile}>{g.steel.profile}</option>{/if}
              </select>
              <select value={g.steel.grade} onchange={(e) => (g.steel!.grade = e.currentTarget.value as SteelGrade)} aria-label="Marca oțelului">
                {#each STEEL_GRADES as gr}<option value={gr}>{gr}</option>{/each}
              </select>
              <span class="muted small">{g.member.section.b}×{g.member.section.h} mm{#if profiles.find((x) => x[0] === g.steel?.profile)}, {profiles.find((x) => x[0] === g.steel?.profile)![3].toLocaleString("ro-RO", { maximumFractionDigits: 1 })} kg/m{/if}</span>
            </td>
            <td class="muted">—</td>
          {:else}
          <td><input class="n" type="number" min="1" max="6" step="1" value={g.pieces ?? 1} onchange={(e) => setPieces(g, Number(e.currentTarget.value))} aria-label="Numărul de piese" title="Piese puse una lângă alta pe direcția b" /></td>
          <td>
            {#if (g.pieces ?? 1) > 1}
              <select value={layoutOf(g)} onchange={(e) => setLayout(g, e.currentTarget.value as Layout)} aria-label="Așezarea pieselor">
                <option value="joined">alăturate, prinse cu tije</option><option value="glued">alăturate, lipite</option><option value="spaced">distanțate</option>
              </select>
            {:else}<span class="muted">—</span>{/if}
          </td>
          <td><input class="n" type="number" min="10" step="10" bind:value={g.member.section.b} aria-label="b, o piesă" /></td>
          <td><input class="n" type="number" min="10" step="10" bind:value={g.member.section.h} aria-label="h" /></td>
          <td>
            <select bind:value={g.member.service_class} aria-label="Clasa de exploatare"><option value="SC1">1</option><option value="SC2">2</option><option value="SC3">3</option></select>
          </td>
          {/if}
          <td>
            <select value={g.sls ?? ""} onchange={(e) => (g.sls = e.currentTarget.value || null)} aria-label="Limita săgeții">
              <option value="">fără</option>
              {#each DEFLECTION_CATEGORIES as c}<option value={c.id}>{c.label}</option>{/each}
            </select>
          </td>
          <td>
            <select value={g.fire ? ([30, 60, 90].includes(g.fire.minutes) ? String(g.fire.minutes) : "x") : ""} onchange={(e) => setFire(g, e.currentTarget.value)} aria-label="Rezistența la foc" title="Verificarea la foc a barelor din grup (SR EN 1995-1-2)">
              <option value="">fără</option><option value="30">R30</option><option value="60">R60</option><option value="90">R90</option>
              {#if g.fire && ![30, 60, 90].includes(g.fire.minutes)}<option value="x">R{g.fire.minutes}</option>{/if}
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
        {#if g.fire}
          <tr class="spaced">
            <td colspan="12">
              <div class="fit"><b>Foc · {g.name}</b>
                <FireForm bind:fire={g.fire} bare all={!g.sls} note={(g.pieces ?? 1) > 1 && (spacedOf(g) || joinedOf(g)) ? "Barele din piese prinse cu tije sau distanțate nu se verifică la foc." : "Dacă o singură grupă cere ψ1, grupările de incendiu ale structurii se fac cu ψ1."} />
              </div>
            </td>
          </tr>
        {/if}
        {#if joinedOf(g) && g.joined}
          <tr class="spaced">
            <td colspan="12">
              <div class="fit"><div class="packs">
                <b>Prinderea pieselor alăturate · {g.name}</b>
                <label><span>Rânduri pe h, pe fiecare plan</span><input type="number" min="1" step="1" bind:value={g.joined.rows} /></label>
                <label><span>Pasul în lungul barei [mm]</span><input type="number" min="20" step="10" bind:value={g.joined.step} /></label>
              </div>
              <FastenerForm bind:fastener={g.joined.fastener} kinds={["nail_ring", "nail_smooth", "screw", "bolt", "dowel"]} />
              </div>
            </td>
          </tr>
        {/if}
        {#if g.spacing && (g.pieces ?? 1) > 1}
          {@const note = layoutNote(g)}
          <tr class="spaced">
            <td colspan="12">
              <div class="fit"><div class="packs">
                <b>Fururi · {g.name}</b>
                <label><span>Distanța dintre piese [mm]</span><input type="number" min="10" step="10" bind:value={g.spacing.gap} /></label>
                <label><span>Lungimea fururii [mm]</span><input type="number" min="50" step="10" bind:value={g.spacing.pack} /></label>
                <label><span>Interax cel mult [m]</span><input type="number" min="0.2" step="0.1" bind:value={g.spacing.step} /></label>
                <label><span>Prindere</span>
                  <select value={g.spacing.joint} onchange={(e) => setJoint(g, e.currentTarget.value as PackJoint)}>
                    <option value="nailed">cuie / șuruburi</option><option value="bolted">buloane cu conectori</option><option value="glued">lipite</option>
                  </select>
                </label>
                {#if g.spacing.fasteners}
                  <label><span>Rânduri pe h</span><input type="number" min="1" step="1" bind:value={g.spacing.fasteners.rows} /></label>
                  <label><span>Tije pe rând</span><input type="number" min="1" step="1" bind:value={g.spacing.fasteners.per_row} /></label>
                {/if}
              </div>
              {#if g.spacing.fasteners}
                <FastenerForm bind:fastener={g.spacing.fasteners.fastener} kinds={g.spacing.joint === "bolted" ? ["bolt"] : ["nail_ring", "nail_smooth", "screw"]} />
              {/if}
              {#if note}<p class="warn small">{note}</p>{/if}
              </div>
            </td>
          </tr>
        {/if}
      {/each}
    </tbody>
  </table>
  <button class="outline small" onclick={add}>+ Secțiune nouă</button>
  <Hint>b e lățimea unei piese. Piesele alăturate prinse cu tije (de ex. clești 2×50×200) lucrează împreună pe h, iar pe direcția b alunecă una față de alta cât le lasă tijele (EC5 Anexa C.2 și Anexa B); se verifică și tijele. „Lipite” le ia ca o singură secțiune n·b × h și e potrivit doar pentru lemn încleiat. Torsiunea se ia pe fiecare piesă. Piesele distanțate se calculează după EC5 Anexa C: fururi la capete și între ele, cu cel puțin trei câmpuri pe piesa continuă; numărul de tije e pe fiecare plan dintre o piesă și o furură, împărțite egal. La buloane se ia capacitatea fără conectori (acoperitor). În îmbinări intră cu golul real: o bară care încape în gol trece printre piese și se prinde cu buloane prin tot. Săgeata se verifică doar pentru grupele cu o limită aleasă.</Hint>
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
  tr.spaced > td { background: #faf8f5; padding: 10px 12px; }
  .fit { max-width: 700px; }
  .packs { display: flex; flex-wrap: wrap; gap: 8px 14px; align-items: end; margin-bottom: 8px; }
  .packs b { flex-basis: 100%; }
  .packs label { display: flex; flex-direction: column; gap: 2px; font-size: 12px; }
  .packs input { width: 110px; }
  .warn { color: #b3261e; margin: 6px 0 0; }
</style>
