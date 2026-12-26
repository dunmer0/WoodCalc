<script lang="ts">
  // Arborele proiectului: date proiect, clădire și 4 categorii de elemente, fiecare cu un singur „+”.
  import { counted } from "../util";
  import { dropStructure } from "../structure/structureShell";
  import { newNode, newPlateNode } from "../nodes/nodes";
  import { newShoe } from "../nodes/shoe";
  import { newFoundation } from "../foundation/foundation";
  import { newNotch } from "../joints/notch";
  import { newSeat } from "../joints/seat";
  import { newAssembly } from "../nodes/assembly";
  import { newBeam, newConnector, newFloor, newHipRoof, newJoint, newOutlineRoof, newPaecoRoof, newPaecoPartition, newPaecoWall, newRafter, newRoof, newTruss, newWall, openProject, select, store, type ViewKind } from "../project.svelte";
  import { fmtNum, pct, utilClass } from "../types";
  import Resizer from "../ui/Resizer.svelte";
  import { newStructure } from "../structure/structure3d";
  import type { DesignKind } from "../design/sizing";
  import TemplatesDialog from "../design/TemplatesDialog.svelte";
  import { insertTemplate, templates, templatesUi } from "../design/userTemplates.svelte";

  const p = $derived(store.project);

  type Group = "simple" | "roof" | "walls" | "space" | "joints" | "found";
  type Row = { kind: ViewKind; index: number; name: string; util: number | null; tag?: string; note?: string };
  type AddItem = { label: string; hint: string; add: () => void };

  let collapsed: Record<Group, boolean> = $state({ simple: false, roof: false, walls: false, space: false, joints: false, found: false });
  let menu: Group | null = $state(null);
  let filter = $state("");

  /** Adaugă un element în lista lui și îl deschide. */
  function push<T>(kind: ViewKind, list: T[], item: T) {
    list.push(item);
    select(kind, list.length - 1);
    menu = null;
  }
  const count = (pred: (x: (typeof p.joints)[number]) => unknown) => p.joints.filter(pred).length + 1;
  const isPaeco = (w: (typeof p.walls)[number]) => w.wall.frame?.kind === "double" || w.group === "paeco";
  const wallCount = (kind: "tf" | "paeco" | "partition") =>
    p.walls.filter((w) => (kind === "partition" ? w.group === "paeco" && w.wall.frame?.kind !== "double" : kind === "paeco" ? w.wall.frame?.kind === "double" : !isPaeco(w))).length + 1;

  const newScissor = (name: string) => {
    const t = newTruss("roof", name);
    t.truss.truss = { kind: "roof", web: "scissor", span: 9, slope_deg: 35, overhang: 0.5, panels: 4, bottom_slope_deg: null };
    return t;
  };
  const addStructure = (kind: Parameters<typeof newStructure>[1], label: string) => push("structure", (p.structures ??= []), newStructure(`${label} S${(p.structures?.length ?? 0) + 1}`, kind));
  const TEMPLATE_KINDS: Record<Group, DesignKind[]> = { simple: ["element"], roof: ["roof", "truss"], walls: ["wall", "floor"], space: ["structure"], joints: [], found: [] };
  const saved = (g: Group) => templates.list.filter((t) => TEMPLATE_KINDS[g].includes(t.kind));

  /** Meniul care ar ieși din fereastră se urcă atât cât să încapă. */
  function fit(node: HTMLElement) {
    const over = node.getBoundingClientRect().bottom - window.innerHeight + 8;
    if (over > 0) node.style.transform = `translateY(-${over}px)`;
  }

  const ADD: Record<Group, AddItem[]> = {
    simple: [
      { label: "Căprior", hint: "grindă înclinată, încărcări pe proiecție", add: () => push("element", p.elements, newRafter(`Căprior C${p.elements.length + 1}`)) },
      { label: "Grindă", hint: "pe reazeme, cu console, încărcări sau eforturi directe", add: () => push("element", p.elements, newBeam(`Grindă G${p.elements.length + 1}`)) },
    ],
    roof: [
      { label: "Șarpantă pe scaune", hint: "căpriori, pane, popi, clești", add: () => push("roof", p.roofs, newRoof(`Șarpantă Ș${p.roofs.length + 1}`)) },
      { label: "Șarpantă în 4 ape", hint: "cu coame, dolii și astereală", add: () => push("roof", p.roofs, newHipRoof(`Șarpantă în 4 ape Ș${p.roofs.length + 1}`)) },
      { label: "Șarpantă pe contur", hint: "plan oarecare, pante pe fiecare latură", add: () => push("roof", p.roofs, newOutlineRoof(`Șarpantă pe contur Ș${p.roofs.length + 1}`)) },
      { label: "Șarpantă din panouri PAECO", hint: "panouri de acoperiș pe grinzi", add: () => push("roof", p.roofs, newPaecoRoof(`Șarpantă PAECO ȘP${p.roofs.filter((r) => r.roof.panel).length + 1}`)) },
      { label: "Fermă de acoperiș", hint: "Fink, W, mansardă, cu noduri", add: () => push("truss", p.trusses, newTruss("roof", `Fermă F${p.trusses.length + 1}`)) },
      { label: "Fermă foarfecă", hint: "tălpi inferioare încrucișate, tavan înclinat", add: () => push("truss", p.trusses, newScissor(`Fermă F${p.trusses.length + 1}`)) },
      { label: "Grindă cu zăbrele", hint: "tălpi paralele: Pratt, Howe, Warren", add: () => push("truss", p.trusses, newTruss("parallel", `Grindă cu zăbrele Z${p.trusses.length + 1}`)) },
    ],
    walls: [
      { label: "Perete timberframe", hint: "montanți, goluri, diafragmă, ancoraje", add: () => push("wall", p.walls, newWall(`Perete P${wallCount("tf")}`)) },
      { label: "Perete PAECO", hint: "panouri cu paie, două fețe", add: () => push("wall", p.walls, newPaecoWall(`Panou PAECO PP${wallCount("paeco")}`)) },
      { label: "Compartimentare PAECO", hint: "perete interior din panouri", add: () => push("wall", p.walls, newPaecoPartition(`Compartimentare PC${wallCount("partition")}`)) },
      { label: "Planșeu din dulapi", hint: "grinzi de planșeu cu placă", add: () => push("floor", p.floors, newFloor(p, `Planșeu PL${p.floors.length + 1}`, false)) },
      { label: "Planșeu din panouri", hint: "panouri PAECO de planșeu", add: () => push("floor", p.floors, newFloor(p, `Planșeu PL${p.floors.length + 1}`, true)) },
    ],
    space: [
      { label: "Structură liberă", hint: "model gol, desenezi barele în 3D", add: () => push("structure", (p.structures ??= []), newStructure(`Structură S${(p.structures?.length ?? 0) + 1}`, "free")) },
      { label: "Garaj / copertină pe stâlpi", hint: "o apă sau două, contrafișe, calcul FE 3D", add: () => push("structure", (p.structures ??= []), newStructure(`Garaj S${(p.structures?.length ?? 0) + 1}`, "garage")) },
      { label: "Carport cu o apă", hint: "grinzi continue, streșini, liber sau lipit de casă", add: () => addStructure("carport", "Carport") },
      { label: "Terasă", hint: "grinzi principale și secundare, liberă sau la casă", add: () => addStructure("terrace", "Terasă") },
      { label: "Mansardă", hint: "pante frânte, pane, clești, stâlpi", add: () => addStructure("mansard", "Mansardă") },
      { label: "Foișor", hint: "4, 6, 8 laturi, căpriori de colț", add: () => push("structure", (p.structures ??= []), newStructure(`Foișor S${(p.structures?.length ?? 0) + 1}`, "gazebo")) },
    ],
    joints: [
      { label: "Îmbinare cu tije", hint: "cuie, șuruburi, buloane, EC5 cap. 8", add: () => push("joint", p.joints, newJoint(`Îmbinare Î${p.joints.length + 1}`)) },
      { label: "Colțar / papuc din catalog (ETA)", hint: "piese metalice cu valori din agremente", add: () => push("joint", p.joints, newConnector(`Conector C${count((j) => j.connector)}`)) },
      { label: "Nod cu plăcuțe pe fețe", hint: "plăcuțe perforate sau plăci custom, cuie, șuruburi, buloane", add: () => push("joint", p.joints, newPlateNode(`Nod N${count((j) => j.node)}`)) },
      { label: "Nod cu mai multe piese", hint: "placă în mijloc sau pe fețe, tije-arc", add: () => push("joint", p.joints, newNode(`Nod N${count((j) => j.node)}`)) },
      { label: "Căprior pe pană", hint: "crestătură și șuruburi, la streașină sau la coamă", add: () => push("joint", p.joints, newSeat(`Căprior pe pană R${count((j) => j.seat)}`)) },
      { label: "Chertare (prag)", hint: "contrafișă / căprior intrat în altă piesă", add: () => push("joint", p.joints, newNotch(`Chertare K${count((j) => j.notch)}`)) },
      { label: "Papuc metalic sudat", hint: "plăci, ancore, rigidizări", add: () => push("joint", p.joints, newShoe(`Papuc P${count((j) => j.shoe)}`)) },
      { label: "Piesă metalică liberă", hint: "editor de plăci 3D", add: () => push("joint", p.joints, newAssembly(`Piesă metalică M${count((j) => j.assembly)}`)) },
    ],
    found: [
      { label: "Talpă izolată", hint: "sub stâlp: presiunea pe teren, ancore în beton", add: () => push("joint", p.joints, newFoundation(p, `Fundație F${foundCount()}`)) },
      { label: "Talpă continuă", hint: "sub perete, pe metru", add: () => push("joint", p.joints, newFoundation(p, `Fundație continuă F${foundCount()}`, true)) },
    ],
  };

  const foundCount = () => p.joints.filter((j) => j.foundation).length + 1;
  const jointKind = (j: (typeof p.joints)[number]) => (j.notch ? "chertare" : j.seat ? "pe pană" : j.node ? "nod" : j.shoe ? "papuc sudat" : j.assembly ? "piesă 3D" : j.connector ? "ETA" : "tije");
  const sectionLabel = (s: { b: number; h: number }) => `${s.b / 10}×${s.h / 10}`;

  const groups = $derived.by((): { id: Group; title: string; rows: Row[] }[] => [
    { id: "simple", title: "Elemente simple", rows: p.elements.map((e, i) => ({ kind: "element", index: i, name: e.beam.name, note: sectionLabel(e.beam.member.section), util: e.lastUtil })) },
    {
      id: "roof",
      title: "Acoperiș",
      rows: [
        ...p.roofs.map((r, i): Row => ({ kind: "roof", index: i, name: r.roof.name, util: r.lastUtil, tag: r.roof.panel ? "PAECO" : undefined })),
        ...p.trusses.map((t, i): Row => ({ kind: "truss", index: i, name: t.truss.name, util: t.lastUtil })),
      ],
    },
    {
      id: "walls",
      title: "Pereți și planșee",
      rows: [
        ...p.walls.map((w, i): Row => ({ kind: "wall", index: i, name: w.wall.name, util: w.lastUtil, tag: isPaeco(w) ? "PAECO" : undefined })),
        ...p.floors.map((f, i): Row => ({ kind: "floor", index: i, name: f.floor.name, util: f.lastUtil, tag: f.floor.kind === "panel" ? "PAECO" : undefined })),
      ],
    },
    { id: "space", title: "Structuri 3D", rows: (p.structures ?? []).map((st, i) => ({ kind: "structure", index: i, name: st.spec.name, note: `${st.spec.bars.length} bare${st.spec.walls?.length ? `, ${counted(st.spec.walls.length, "perete", "pereți")}` : ""}`, util: st.lastUtil })) },
    { id: "joints", title: "Îmbinări", rows: p.joints.flatMap((j, i): Row[] => (j.foundation ? [] : [{ kind: "joint", index: i, name: j.name, note: jointKind(j), util: j.lastUtil }])) },
    { id: "found", title: "Fundații", rows: p.joints.flatMap((j, i): Row[] => (j.foundation ? [{ kind: "joint", index: i, name: j.name, note: j.foundation.footing.kind === "strip" ? "continuă" : "izolată", util: j.lastUtil }] : [])) },
  ]);

  const visible = (r: Row) => !filter || r.name.toLowerCase().includes(filter.toLowerCase());
  const isActive = (r: Row) => store.view.kind === r.kind && store.view.index === r.index;

  /** Șterge elementul și închide vederea lui dacă era deschisă (indicii din listă se mută). */
  function remove(r: Row) {
    const v = store.view;
    if (r.kind === "element") p.elements.splice(r.index, 1);
    else if (r.kind === "roof") p.roofs.splice(r.index, 1);
    else if (r.kind === "truss") p.trusses.splice(r.index, 1);
    else if (r.kind === "joint") p.joints.splice(r.index, 1);
    else if (r.kind === "floor") p.floors.splice(r.index, 1);
    else if (r.kind === "structure") {
      const [st] = p.structures?.splice(r.index, 1) ?? [];
      if (st) dropStructure(p, st.id);
    }
    else if (r.kind === "wall") {
      const id = p.walls[r.index].id;
      p.walls.splice(r.index, 1);
      if (p.building) p.building.walls = p.building.walls.filter((w) => w.wall !== id);
    }
    if (v.kind === r.kind) {
      if (v.index === r.index) select("element", 0);
      else if (v.index > r.index) select(r.kind, v.index - 1);
    }
  }
</script>

<svelte:window onkeydown={(e) => { if (e.key === "Escape") menu = null; }} />

<nav aria-label="Elemente" class="sidebar">
  <Resizer pane="sideW" label="Lățimea arborelui" />
  <input class="search" type="search" aria-label="Caută element" placeholder="Caută element…" bind:value={filter} />

  <div class="tree-row">
    <button class="tree-item project" onclick={() => openProject("loads")}>
      <span><strong>Date proiect</strong></span>
      <span class="muted small">editează</span>
    </button>
  </div>
  <div class="project-summary muted small">
    s<sub>k</sub> {fmtNum(p.snow.s_k)} · q<sub>b</sub> {fmtNum(p.wind.q_b)} ·
    {#if p.seismic?.enabled}a<sub>g</sub> {fmtNum(p.seismic.site.a_g)}g{:else}fără seism{/if}
    · <button class="link small" onclick={() => openProject("actions")}>{p.actions.length} acțiuni</button>
  </div>

  <div class="side-title spaced">Clădire</div>
  <div class="tree-row">
    <button class="tree-item" class:active={store.view.kind === "building"} onclick={() => select("building")}>
      <span>Plan pe niveluri</span>
      <span class="muted small">{p.building?.walls.length ?? 0} pereți</span>
    </button>
  </div>

  {#each groups as g}
    <div class="side-title spaced group-head">
      <button class="link group-toggle" aria-expanded={!collapsed[g.id]} onclick={() => (collapsed[g.id] = !collapsed[g.id])}>
        <span aria-hidden="true">{collapsed[g.id] ? "▸" : "▾"}</span> {g.title} <span class="count">{g.rows.length}</span>
      </button>
      <button class="outline add" aria-label="Adaugă în {g.title}" aria-expanded={menu === g.id} aria-haspopup="menu" onclick={() => (menu = menu === g.id ? null : g.id)}>+</button>
      {#if menu === g.id}
        <div class="add-menu" use:fit role="menu" aria-label="Adaugă în {g.title}">
          {#each ADD[g.id] as a}
            <button class="tree-item" role="menuitem" onclick={a.add}>
              <span>{a.label}</span>
              <span class="muted small">{a.hint}</span>
            </button>
          {/each}
          {#if saved(g.id).length}
            <div class="menu-title muted small">Șabloanele tale</div>
            {#each saved(g.id) as t (t.id)}
              <button class="tree-item" role="menuitem" onclick={() => { insertTemplate(t); menu = null; }}><span>{t.name}</span></button>
            {/each}
          {/if}
          {#if g.id !== "joints" && g.id !== "found"}
            <button class="link small manage" role="menuitem" onclick={() => { templatesUi.manage = true; menu = null; }}>{templates.list.length ? "Gestionează șabloanele…" : "Importă șabloane…"}</button>
          {/if}
        </div>
      {/if}
    </div>
    {#if !collapsed[g.id]}
      {#each g.rows.filter(visible) as r (r.kind + r.index)}
        <div class="tree-row">
          <button class="tree-item" class:active={isActive(r)} onclick={() => select(r.kind, r.index)}>
            <span>
              {r.name}{#if r.note}<span class="muted">{" · "}{r.note}</span>{/if}
              {#if r.tag}<span class="tag">{r.tag}</span>{/if}
            </span>
            {#if r.util !== null}<span class="mono {utilClass(r.util)}">{pct(r.util)}</span>{/if}
          </button>
          <button class="small ghost" aria-label="Șterge {r.name}" onclick={() => remove(r)}>✕</button>
        </div>
      {:else}
        {#if !filter}<div class="empty muted small">Niciun element. Adaugă cu „+”.</div>{/if}
      {/each}
    {/if}
  {/each}
</nav>
{#if templatesUi.manage}<TemplatesDialog design={null} />{/if}

<style>
  .search { margin-bottom: 8px; }
  .project { background: #efe7dc; }
  .project-summary { padding: 2px 8px 4px; line-height: 1.6; }
  .group-head { position: relative; padding-right: 0; }
  .group-toggle { color: inherit; font: inherit; letter-spacing: inherit; text-transform: inherit; text-decoration: none; padding: 0; }
  .count { font-weight: 500; margin-left: 4px; }
  .add { min-height: 0; border-radius: 6px; width: 26px; height: 24px; padding: 0; line-height: 1; color: var(--ink); font-size: 15px; }
  .add[aria-expanded="true"] { background: var(--ink, #1d1f23); color: #fff; border-color: var(--ink, #1d1f23); }
  .add-menu { position: absolute; z-index: 20; top: 100%; left: 8px; right: -150px; background: #fff; border: 1px solid var(--line, #d6d3ce); border-radius: 10px; box-shadow: 0 8px 24px rgb(0 0 0 / 0.12); padding: 6px; display: flex; flex-direction: column; text-transform: none; letter-spacing: normal; font-weight: 400; }
  .add-menu .tree-item { flex: none; flex-direction: column; align-items: flex-start; gap: 1px; padding: 7px 8px; font-size: 13px; }
  .menu-title { padding: 8px 8px 2px; border-top: 1px solid var(--line); margin-top: 4px; font-weight: 600; }
  .manage { text-align: left; padding: 6px 8px; }
  .tag { font-size: 10px; font-weight: 700; color: #6b4a1f; background: #f3e6d3; border-radius: 4px; padding: 1px 5px; margin-left: 6px; }
  .empty { padding: 4px 8px; }
</style>
