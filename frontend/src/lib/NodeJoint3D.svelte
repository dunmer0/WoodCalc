<script lang="ts">
  // Îmbinarea unui nod din structura 3D: alegi alcătuirea (plăcuțe, cuie, șuruburi, buloane) și,
  // dacă nodul are bare în mai multe plane, planul; se creează un nod în „Îmbinări” cu piesele,
  // unghiurile și eforturile de la capetele barelor, pe acțiuni.
  import { newJoint, select, store } from "./project.svelte";
  import { newNotch } from "./notch";
  import { nodeUtils } from "./assembly";
  import { applySetup, fitPlate, type PlateSetup } from "./plateSetup";
  import { structureNode, structureNodePlanes, type Node3dKind, type NodePlane, type StructureSpec } from "./structure3d";

  let { spec, node, structureId = "" }: { spec: StructureSpec; node: number; structureId?: string } = $props();
  const p = $derived(store.project);
  let planes = $state<NodePlane[]>([]);
  let plane = $state(0);
  let error = $state("");
  let busy = $state(false);

  // plăcuțele: poziția, tipul și prinderea alese înainte de a crea nodul
  const PLATES: { id: string; label: string; setup: PlateSetup }[] = [
    { id: "perf-nail", label: "Perforate pe ambele fețe, cuie", setup: { place: "both", perforated: true, fix: "nail" } },
    { id: "perf-screw", label: "Perforate pe ambele fețe, șuruburi", setup: { place: "both", perforated: true, fix: "screw" } },
    { id: "perf-one", label: "Perforată pe o față, cuie", setup: { place: "one", perforated: true, fix: "nail" } },
    { id: "own-screw", label: "Custom pe ambele fețe, șuruburi", setup: { place: "both", perforated: false, fix: "screw" } },
    { id: "own-bolt", label: "Custom pe ambele fețe, buloane", setup: { place: "both", perforated: false, fix: "bolt" } },
    { id: "slot", label: "Custom în mijloc (fantă), dornuri", setup: { place: "slot", perforated: false, fix: "dowel" } },
  ];
  let plateId = $state("perf-nail");

  const KINDS: { id: Node3dKind | "notch"; label: string; title: string }[] = [
    { id: "nails", label: "Cuie", title: "Lemn pe lemn, cuie" },
    { id: "screws", label: "Șuruburi", title: "Lemn pe lemn, șuruburi pentru lemn" },
    { id: "bolts", label: "Buloane", title: "Lemn pe lemn, buloane M12" },
    { id: "notch", label: "Chertare", title: "Piesa înclinată comprimată intră cu un prag în piesa-reazem" },
  ];

  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const key = JSON.stringify([spec.nodes, spec.bars, node]);
    void key;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        planes = await structureNodePlanes($state.snapshot(spec), $state.snapshot(p.actions), $state.snapshot(p.snow), $state.snapshot(p.wind), node);
        if (plane >= planes.length) plane = 0;
        error = planes.length ? "" : "Nodul are mai puțin de două bare care nu sunt în prelungire: nu e o îmbinare.";
      } catch (e) {
        planes = [];
        error = String(e);
      }
    }, 150);
  });

  /** Chertarea: piesa-reazem a nodului primește piesa înclinată cea mai comprimată */
  async function createNotch() {
    busy = true;
    try {
      const r = await structureNode($state.snapshot(spec), $state.snapshot(p.actions), $state.snapshot(p.snow), $state.snapshot(p.wind), node, planes[plane]?.normal ?? null, "bolts");
      const ms = r.input.spec.members;
      const ci = r.input.spec.bearing;
      const chord = ms[ci];
      const fold = (d: number) => { const x = Math.abs((((d % 180) + 180) % 180)); return x > 90 ? 180 - x : x; };
      const comp = (i: number) => Math.max(0, ...r.input.forces.map((f) => -(f[i]?.n ?? 0)));
      const cand = ms.map((m, i) => ({ i, a: fold(m.angle_deg - chord.angle_deg) })).filter((x) => x.i !== ci && x.a > 10 && x.a < 80);
      if (!cand.length) throw new Error("În nod nu e o piesă înclinată (10°…80°) față de piesa-reazem: chertarea nu se aplică.");
      cand.sort((x, y) => comp(y.i) - comp(x.i));
      const st = ms[cand[0].i];
      const alpha = Math.round(cand[0].a * 10) / 10;
      const tmax = chord.h / (alpha <= 50 ? 4 : alpha >= 60 ? 6 : 4 + ((alpha - 50) / 10) * 2);
      const t_v = Math.max(10, Math.floor((0.8 * tmax) / 5) * 5);
      const j = newNotch(`${spec.name} · nodul ${node + 1} · chertare`);
      j.mode = "actions";
      j.notch = {
        spec: { kind: "front", strut: st.material, chord: chord.material, b: Math.min(st.b, chord.b), chord_h: chord.h, strut_h: st.h, alpha_deg: alpha, t_v, l_v: Math.max(200, 8 * t_v), service_class: r.input.spec.service_class },
        forces: r.input.forces.map((f) => -(f[cand[0].i]?.n ?? 0)),
        direct: [],
        actions: r.input.actions,
        names: [st.name, chord.name],
        notes: [
          `${st.name} intră cu un prag în ${chord.name} (α = ${alpha}°). t_v propus = 80% din adâncimea maximă; l_v (lemnul din fața pragului, până la capătul piesei) e presupus ${Math.max(200, 8 * t_v)} mm: verifică-l pe detaliu.`,
          ...(cand.length > 1 ? [`În nod mai sunt piese înclinate (${cand.slice(1).map((x) => ms[x.i].name).join(", ")}); aici s-a luat cea mai comprimată.`] : []),
        ],
      };
      if (structureId) j.from3d = { structure: structureId, node, normal: planes[plane]?.normal ?? null, kind: "notch" };
      p.joints.push(j);
      select("joint", p.joints.length - 1);
      error = "";
    } catch (e) {
      error = String(e instanceof Error ? e.message : e);
    } finally {
      busy = false;
    }
  }

  async function create(kind: Node3dKind) {
    busy = true;
    try {
      const r = await structureNode($state.snapshot(spec), $state.snapshot(p.actions), $state.snapshot(p.snow), $state.snapshot(p.wind), node, planes[plane]?.normal ?? null, kind);
      if (kind === "plates") {
        const { spec: s, actions, forces } = r.input;
        applySetup(s, PLATES.find((x) => x.id === plateId)!.setup);
        // nota din core descrie plăcuța ei implicită, nu alcătuirea aleasă aici
        r.notes = r.notes.map((n) => n.startsWith("Tijele sunt propuse") ? "Tijele sunt propuse după secțiunile pieselor. Verifică numărul, distanțele și capetele pieselor, care sunt estimate." : n);
        if (s.plate?.perforated) {
          const { quick, full } = nodeUtils({ actions, forces, direct: [] });
          const f = await fitPlate(s, quick, full);
          r.notes.push(f.utilization <= 1
            ? `Plăcuța ${f.model} e cea mai mică din catalog care ține eforturile din nod.`
            : "Nicio plăcuță din catalog nu ține eforturile din nod cu tijele propuse. Alege o placă custom, mai groasă, sau alte tije.");
        }
      }
      const j = newJoint(r.name);
      j.mode = "actions";
      j.node = { spec: r.input.spec, forces: r.input.forces, direct: [], actions: r.input.actions, notes: r.notes };
      if (structureId) j.from3d = { structure: structureId, node, normal: planes[plane]?.normal ?? null, kind };
      p.joints.push(j);
      select("joint", p.joints.length - 1);
      error = "";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="nj">
  <h3>Îmbinare în nod</h3>
  {#if planes.length > 1}
    <label><span>Planul nodului</span>
      <select bind:value={plane}>{#each planes as pl, k}<option value={k}>{pl.label}</option>{/each}</select>
    </label>
  {:else if planes.length === 1}
    <p class="muted">{planes[0].label}</p>
  {/if}
  <label><span>Plăcuțe metalice</span>
    <select bind:value={plateId}>{#each PLATES as x}<option value={x.id}>{x.label}</option>{/each}</select>
  </label>
  <button class="small outline" disabled={busy || !planes.length} onclick={() => create("plates")}>{busy ? "Caut plăcuța potrivită…" : "Creează nodul cu plăcuțe"}</button>
  <p class="muted">Sau lemn pe lemn:</p>
  <div class="kinds">
    {#each KINDS as k}
      <button class="small outline" title={k.title} disabled={busy || !planes.length} onclick={() => (k.id === "notch" ? createNotch() : create(k.id))}>{k.label}</button>
    {/each}
  </div>
  <p class="muted">Se creează un nod în Îmbinări, cu piesele, unghiurile și eforturile de la capetele barelor pe fiecare acțiune. Tijele sunt propuse; le ajustezi acolo.</p>
  {#if error}<p class="bad">{error}</p>{/if}
</div>

<style>
  .nj { display: flex; flex-direction: column; gap: 6px; border-top: 1px solid var(--line, #e3e6ea); padding-top: 8px; margin-top: 6px; }
  .kinds { display: flex; flex-wrap: wrap; gap: 6px; }
</style>
