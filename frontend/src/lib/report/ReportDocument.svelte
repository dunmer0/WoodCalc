<script lang="ts">
  // Breviarul de calcul ca document HTML pentru tipărire (A4). Același document apare în previzualizare
  // și în fereastra de tipărire („Salvează ca PDF”).
  import BeamScheme from "../element/BeamScheme.svelte";
  import Diagram from "../element/Diagram.svelte";
  import RoofDrawing from "../roof/RoofDrawing.svelte";
  import RoofElevation from "../roof/RoofElevation.svelte";
  import HipPlan from "../roof/HipPlan.svelte";
  import ValleyPlan from "../roof/ValleyPlan.svelte";
  import GeneratedPlan from "../roof/GeneratedPlan.svelte";
  import TrussDrawing from "../truss/TrussDrawing.svelte";
  import WallDrawing from "../wall/WallDrawing.svelte";
  import StructureDrawing from "../structure/StructureDrawing.svelte";
  import SeatSketch from "../joints/SeatSketch.svelte";
  import NmChart from "../element/NmChart.svelte";
  import type { Project } from "../project.svelte";
  import { EXPOSURES, TERRAINS, durationLabel, fmtNum, pct, utilClass, type CheckResult, type MaterialEntry } from "../types";
  import { KIND_LABELS, actionKindLabel, type Block, type Fig, type Section } from "./build";
  import CheckGroupView from "./CheckGroupView.svelte";
  import { symHtml } from "./formulas";
  import JointBlock from "./JointBlock.svelte";
  import type { CompanySettings } from "./settings.svelte";

  let { project, sections, settings, materials, used }: {
    project: Project; sections: Section[]; settings: CompanySettings; materials: MaterialEntry[]; used: string[];
  } = $props();

  const o = $derived(project.report);
  const info = $derived(project.info);
  const level = $derived(o.level);
  const detailed = $derived(level === "detailed");
  const title = $derived(info.title || project.name);
  const dateText = $derived(info.date ? new Date(info.date).toLocaleDateString("ro-RO") : "");
  const mats = $derived(materials.filter((m) => used.includes(m.id)));

  // numerotarea capitolelor
  const images = $derived((o.images ?? []).filter((i) => i.on));
  const imagesAt = $derived((o.general ? 1 : 0) + (o.summary ? 1 : 0) + 1);
  const offset = $derived(imagesAt - (images.length ? 0 : 1));
  /** Verificarea cu utilizarea cea mai mare dintr-un bloc, cu ipoteza ei */
  const worst = (b: Block) => b.groups.flatMap((g) => g.checks.map((c) => ({ c, g: g.title }))).reduce<{ c: CheckResult; g: string } | null>((m, x) => (!m || x.c.utilization > m.c.utilization ? x : m), null);
  const total = (a: { parts: { projected: number }[] }) => a.parts.reduce((x, p) => x + p.projected, 0);
  const maxUtil = $derived(sections.reduce((m, s) => Math.max(m, s.util), 0));
  const failing = $derived(sections.filter((s) => s.util > 1 + 1e-9 || s.error));
  const signer = $derived([settings.engineer_title, settings.engineer].filter(Boolean).join(" "));
</script>

<article class="report-doc">
  {#if o.cover}
    <section class="cover">
      <div class="cover-top">
        {#if settings.logo}<img class="logo" src={settings.logo} alt="Logo" />{/if}
        <div class="firm">
          {#if settings.company}<strong>{settings.company}</strong>{/if}
          {#if settings.address}<span>{settings.address}</span>{/if}
          {#if settings.registration}<span>{settings.registration}</span>{/if}
          {#if settings.contact}<span>{settings.contact}</span>{/if}
        </div>
      </div>
      <div class="cover-mid">
        <p class="kicker">{info.part}</p>
        <h1>BREVIAR DE CALCUL</h1>
        <p class="obj">{title}</p>
        <table class="id"><tbody>
          {#if info.beneficiary}<tr><th>Beneficiar</th><td>{info.beneficiary}</td></tr>{/if}
          {#if info.location}<tr><th>Amplasament</th><td>{info.location}</td></tr>{/if}
          {#if info.number}<tr><th>Nr. proiect</th><td>{info.number}</td></tr>{/if}
          {#if info.phase}<tr><th>Faza</th><td>{info.phase}</td></tr>{/if}
          {#if dateText}<tr><th>Data</th><td>{dateText}</td></tr>{/if}
        </tbody></table>
      </div>
      <table class="signatures">
        <thead><tr><th>Calitatea</th><th>Numele</th><th>Semnătura</th></tr></thead>
        <tbody>
          <tr><td>{settings.engineer_role || "Proiectant"}</td><td>{signer}</td><td></td></tr>
          {#if settings.checker}<tr><td>Verificat</td><td>{settings.checker}</td><td></td></tr>{/if}
        </tbody>
      </table>
      <p class="gen muted">Întocmit cu WoodCalc · calcul conform SR EN 1995-1-1, NP 005-2022, CR 0-2012</p>
    </section>
  {/if}

  {#if o.general}
    <section class="chapter">
      <h2>1. Date generale</h2>
      <h3>1.1 Normative</h3>
      <ul class="norms">
        <li>SR EN 1995-1-1:2004 + A1:2008 + AC:2006 + NB:2008 – Proiectarea structurilor de lemn. Reguli generale.</li>
        <li>NP 005-2022 – Normativ privind proiectarea și verificarea construcțiilor din lemn.</li>
        <li>CR 0-2012 – Cod de proiectare. Bazele proiectării construcțiilor.</li>
        <li>CR 1-1-3/2012 – Evaluarea acțiunii zăpezii asupra construcțiilor.</li>
        <li>CR 1-1-4/2012 – Evaluarea acțiunii vântului asupra construcțiilor.</li>
      </ul>
      <h3>1.2 Materiale</h3>
      {#if mats.length}
        <table class="rt">
          <thead><tr><th>Clasa</th><th class="num">f<sub>m,k</sub></th><th class="num">f<sub>t,0,k</sub></th><th class="num">f<sub>c,0,k</sub></th><th class="num">f<sub>c,90,k</sub></th><th class="num">f<sub>v,k</sub></th><th class="num">E<sub>0,mean</sub></th><th class="num">E<sub>0,05</sub></th><th class="num">G<sub>mean</sub></th><th class="num">ρ<sub>k</sub></th><th class="num">ρ<sub>mean</sub></th></tr></thead>
          <tbody>
            {#each mats as m}
              {@const q = m.props}
              <tr><td>{m.name}</td><td class="num">{fmtNum(q.f_m_k, 1)}</td><td class="num">{fmtNum(q.f_t0_k, 1)}</td><td class="num">{fmtNum(q.f_c0_k, 1)}</td><td class="num">{fmtNum(q.f_c90_k, 1)}</td><td class="num">{fmtNum(q.f_v_k, 1)}</td><td class="num">{fmtNum(q.e0_mean, 0)}</td><td class="num">{fmtNum(q.e0_05, 0)}</td><td class="num">{fmtNum(q.g_mean, 0)}</td><td class="num">{fmtNum(q.rho_k, 0)}</td><td class="num">{fmtNum(q.rho_mean, 0)}</td></tr>
            {/each}
          </tbody>
        </table>
        <p class="note">Rezistențe și module în N/mm², densități în kg/m³ (SR EN 338, SR EN 14080). γ<sub>M</sub> = 1,30 lemn masiv, 1,25 lemn încleiat, 1,30 îmbinări (NB); k<sub>mod</sub> și k<sub>def</sub> după EC5 Tabelele 3.1 și 3.2.</p>
      {/if}
      <h3>1.3 Acțiuni</h3>
      <table class="rt">
        <thead><tr><th>Acțiunea</th><th>Tip</th><th>Durata (k<sub>mod</sub>)</th><th>Grup exclusiv</th></tr></thead>
        <tbody>
          {#each project.actions as a}
            <tr><td>{a.name}</td><td>{actionKindLabel(a.kind)}</td><td>{a.duration ? durationLabel(a.duration) : "implicită după tip"}</td><td>{a.exclusive_group ?? "–"}</td></tr>
          {/each}
        </tbody>
      </table>
      <table class="kv"><tbody>
        <tr><th>Zăpadă (CR 1-1-3)</th><td>s<sub>k</sub> = {fmtNum(project.snow.s_k)} kN/m² · clasa de importanță {project.snow.importance} · expunere {EXPOSURES.find((e) => e.id === project.snow.exposure)?.label.toLowerCase()} · C<sub>t</sub> = {fmtNum(project.snow.c_t)}{project.snow.snow_guards ? " · cu parazăpezi" : ""}</td></tr>
        <tr><th>Vânt (CR 1-1-4)</th><td>q<sub>b</sub> = {fmtNum(project.wind.q_b)} kPa · teren {TERRAINS.find((t) => t.id === project.wind.terrain)?.label} · z<sub>e</sub> = {fmtNum(project.wind.z_e)} m{project.wind.building ? ` · clădire ${fmtNum(project.wind.building.length)} × ${fmtNum(project.wind.building.width)} m` : ""}{project.wind.internal_pressure ? " · c_pi = +0,2 / −0,3" : ""}</td></tr>
      </tbody></table>
      <h3>1.4 Combinații de acțiuni (CR 0-2012)</h3>
      <div class="formula">SLU, gruparea fundamentală: Σ 1,35·G<sub>k,j</sub> + 1,5·Q<sub>k,1</sub> + Σ 1,5·ψ<sub>0,i</sub>·Q<sub>k,i</sub> (și 1,0·G<sub>k,j</sub> când permanenta este favorabilă)</div>
      <div class="formula">SLS: caracteristică Σ G<sub>k,j</sub> + Q<sub>k,1</sub> + Σ ψ<sub>0,i</sub>·Q<sub>k,i</sub> · cvasipermanentă Σ G<sub>k,j</sub> + Σ ψ<sub>2,i</sub>·Q<sub>k,i</sub></div>
      <p class="note">Fiecare acțiune variabilă este pe rând predominantă; dintr-un grup exclusiv intră cel mult una. k<sub>mod</sub> se ia după acțiunea de durata cea mai scurtă din combinație. Calculul static: metoda deplasărilor pe bare 2D (bare Timoshenko), fără elemente finite.</p>
    </section>
  {/if}

  {#if o.summary}
    <section class="chapter">
      <h2>{o.general ? 2 : 1}. Sumarul verificărilor</h2>
      <table class="rt">
        <thead><tr><th>Element</th><th>Descriere</th><th class="num">Utilizare maximă</th></tr></thead>
        <tbody>
          {#each sections as s}
            <tr class="sum-head"><td>{s.title}</td><td>{@html s.error ? "eroare de calcul" : symHtml(s.subtitle)}</td><td class="num {utilClass(s.util)}">{s.error ? "–" : pct(s.util)}</td></tr>
            {#if detailed}
              {#each s.blocks as b}<tr class="sum-sub"><td>· {b.title}</td><td>{@html symHtml(b.info ?? "")}</td><td class="num {utilClass(b.util)}">{pct(b.util)}</td></tr>{/each}
              {#if s.joints.length > 4}
                {@const jm = Math.max(...s.joints.map((j) => j.report.max_utilization))}
                <tr class="sum-sub"><td>· Îmbinări ({s.joints.length})</td><td>cea mai solicitată: {s.joints.find((j) => j.report.max_utilization === jm)?.title}</td><td class="num {utilClass(jm)}">{pct(jm)}</td></tr>
              {:else}
                {#each s.joints as j}<tr class="sum-sub"><td>· {j.title}</td><td>{j.report.title}</td><td class="num {utilClass(j.report.max_utilization)}">{pct(j.report.max_utilization)}</td></tr>{/each}
              {/if}
            {/if}
          {/each}
        </tbody>
      </table>
      <p class="verdict {failing.length ? 'bad' : 'ok'}">
        {#if failing.length}Nu îndeplinesc condițiile: {failing.map((s) => s.title).join(", ")}.{:else}Toate elementele verificate îndeplinesc condițiile SLU și SLS (utilizarea maximă {pct(maxUtil)}).{/if}
      </p>
    </section>
  {/if}

  {#if images.length}
    <section class="chapter">
      <h2>{imagesAt}. Vederi 3D</h2>
      {#each images as im, i (im.id)}
        <figure class="fig shot3d"><img src={im.src} alt={im.caption} /><figcaption>Fig. {i + 1}{im.caption ? ` · ${im.caption}` : ""}</figcaption></figure>
      {/each}
    </section>
  {/if}

  {#each sections as s, si}
    {@const n = offset + si + 1}
    <section class="chapter" class:element={level !== "brief"}>
      <h2>{n}. {s.title}</h2>
      <p class="subtitle">{KIND_LABELS[s.kind]} · {@html symHtml(s.subtitle)}{#if !s.error} · utilizare maximă <span class={utilClass(s.util)}>{pct(s.util)}</span>{/if}</p>
      {#if s.error}
        <p class="bad">Elementul nu a putut fi calculat: {s.error}</p>
      {:else if level === "brief"}
        <table class="rt brief">
          <thead><tr><th>Piesa</th><th>Secțiune</th><th>Verificarea determinantă</th><th class="num">Utilizare</th></tr></thead>
          <tbody>
            {#each s.blocks as b}
              {@const w = worst(b)}
              <tr><td>{b.title}</td><td>{@html symHtml(b.info ?? "")}</td><td>{#if w}{@html symHtml(w.c.title)} <span class="muted">({w.c.reference}{w.g ? `; ${w.g.replace(/ · (N|F) = .*/, "")}` : ""})</span>{/if}</td><td class="num {utilClass(b.util)}">{pct(b.util)}</td></tr>
            {/each}
            {#if o.joints}{#each s.joints as j}<tr><td>{j.title}</td><td>{j.report.title}</td><td>{j.report.governing !== null ? j.report.cases[j.report.governing].name : ""}</td><td class="num {utilClass(j.report.max_utilization)}">{pct(j.report.max_utilization)}</td></tr>{/each}{/if}
          </tbody>
        </table>
      {:else}
        <h3>{n}.1 Date de intrare</h3>
        <table class="kv"><tbody>{#each s.data as [k, v]}<tr><th>{k}</th><td>{@html symHtml(v)}</td></tr>{/each}</tbody></table>
        {#each s.tables as t}
          {#if detailed || !t.wide}
            <h5>{t.title}</h5>
            <table class="rt" class:wide={t.wide}>
              <thead><tr>{#each t.head as h}<th>{@html symHtml(h)}</th>{/each}</tr></thead>
              <tbody>{#each t.rows as r}<tr>{#each r as c}<td>{@html symHtml(c)}</td>{/each}</tr>{/each}</tbody>
            </table>
          {/if}
        {/each}

        {#if s.figs.length}
          <h3>{n}.2 Schema</h3>
          {#each s.figs as f}
            {@render fig(f)}
          {/each}
        {/if}

        <h3>{n}.{s.figs.length ? 3 : 2} Verificări</h3>
        {#each s.blocks as b}
          <div class="block">
            <div class="block-head"><h4>{b.title}</h4><span class="u {utilClass(b.util)}">{pct(b.util)}</span></div>
            {#if b.info}<p class="line">{@html symHtml(b.info)}</p>{/if}
            {#each b.lines as l}<p class="line">{@html symHtml(l)}</p>{/each}
            {#if o.diagrams}{#each b.figs as f}{@render fig(f)}{/each}{/if}
            {#each b.groups as g}<CheckGroupView group={g} {level} />{/each}
          </div>
        {/each}

        {#if o.joints && s.joints.length}
          <h3>{n}.{s.figs.length ? 4 : 3} Îmbinări (EC5 cap. 8)</h3>
          {#each s.joints as j}<JointBlock item={j} {level} />{/each}
        {/if}

        {#if s.notes.length}
          {#each s.notes as t}<p class="note">{@html symHtml(t)}</p>{/each}
        {/if}

        {#if detailed && o.combos && s.combos.length}
          <h5>Combinațiile calculate ({s.combos.length})</h5>
          <table class="rt combos">
            <tbody>
              {#each s.combos as c}<tr class:gov={c.gov}><td>{c.name}{c.gov ? " ★" : ""}</td><td class="num {utilClass(c.util)}">{pct(c.util)}</td></tr>{/each}
            </tbody>
          </table>
        {/if}
      {/if}
    </section>
  {/each}
</article>

{#snippet fig(f: Fig)}
  {#if f.kind === "beam"}
    <figure class="fig"><BeamScheme element={f.element} parts={f.a.parts} supportX={f.a.support_x} actions={f.actions} snow={f.a.snow} wind={f.a.wind} /><figcaption>Schema statică și încărcările caracteristice</figcaption></figure>
  {:else if f.kind === "diagrams"}
    {@const c = f.a.combos[f.combo]}
    <div class="diag-row">
      <Diagram title="M" unit="kNm" invert color="#1d5fa8" fill="#dde9f7" total={total(f.a)} supports={f.a.support_x} series={c.diagrams.map((d) => d.map((p) => ({ x: p.x, y: p.m })))} />
      <Diagram title="V" unit="kN" color="#b85c1a" fill="#fde7d6" total={total(f.a)} supports={f.a.support_x} series={c.diagrams.map((d) => d.map((p) => ({ x: p.x, y: p.v })))} />
      {#if f.n}<Diagram title="N" unit="kN" color="#5a3f99" fill="#e8e3f3" total={total(f.a)} supports={f.a.support_x} series={c.diagrams.map((d) => d.map((p) => ({ x: p.x, y: p.n })))} />{/if}
      <Diagram title="w_net,fin" unit="mm" invert color="#2e7d4f" fill="#dcefe3" total={total(f.a)} supports={f.a.support_x} series={f.a.sls.map((x) => x.curve.map((p) => ({ x: p.x, y: p.w_fin })))} />
    </div>
    <p class="figcap">Diagramele de eforturi în combinația {c.combination.name}; săgeata finală netă (înfășurătoare SLS).</p>
  {:else if f.kind === "roof"}
    <figure class="fig"><RoofDrawing g={f.g} analysis={f.a} /><figcaption>Secțiune transversală, cu utilizarea elementelor</figcaption></figure>
  {:else if f.kind === "roof_elevation"}
    <figure class="fig"><RoofElevation layout={f.layout} purlin={f.purlin} index={f.index} height={f.purlin.posts[0]?.length ?? 2} /><figcaption>Vedere în lung · {f.purlin.name.toLowerCase()}</figcaption></figure>
  {:else if f.kind === "hip_plan"}
    <figure class="fig"><HipPlan g={f.g} hip={f.hip} result={f.a} /><figcaption>Planul acoperișului în 4 ape, cu utilizarea căpriorilor de colț și a ciungilor</figcaption></figure>
  {:else if f.kind === "valley_plan"}
    <figure class="fig"><ValleyPlan g={f.g} v={f.v} result={f.a} /><figcaption>Planul doliei, cu utilizarea căpriorului de dolie și a ciungilor</figcaption></figure>
  {:else if f.kind === "gen_plan"}
    <figure class="fig"><GeneratedPlan result={f.a} view={f.view} /><figcaption>{f.view === "plan" ? "Planul acoperișului generat pe contur, cu utilizarea căpriorilor de colț și a doliilor" : "Vedere axonometrică a acoperișului generat"}</figcaption></figure>
  {:else if f.kind === "truss"}
    <figure class="fig"><TrussDrawing layout={f.layout} analysis={f.a} view="util" /><figcaption>Geometria fermei și utilizarea barelor</figcaption></figure>
    {#if detailed}
      <figure class="fig"><TrussDrawing layout={f.layout} analysis={f.a} view="n" combo={f.a.governing} /><figcaption>Eforturi axiale N [kN] în combinația determinantă</figcaption></figure>
    {/if}
  {:else if f.kind === "nm"}
    <figure class="fig"><NmChart diagram={f.diagram} points={f.points} trajectory={f.trajectory} /><figcaption>{f.caption}</figcaption></figure>
  {:else if f.kind === "seat"}
    <figure class="fig"><SeatSketch spec={f.spec} geometry={f.geometry} /><figcaption>Căpriorul pe pană, în planul lui vertical; cu roșu suprafața de rezemare</figcaption></figure>
  {:else if f.kind === "structure"}
    <figure class="fig"><StructureDrawing spec={f.spec} analysis={f.a} /><figcaption>Vedere axonometrică a structurii, cu utilizarea barelor (verde / galben / roșu); încastrările = pătrat, articulațiile = triunghi</figcaption></figure>
  {:else if f.kind === "wall"}
    <figure class="fig"><WallDrawing wall={f.wall} analysis={f.a} /><figcaption>Elevația peretelui, cu utilizarea elementelor</figcaption></figure>
  {/if}
{/snippet}
