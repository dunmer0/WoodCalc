<script lang="ts">
  import Tabs from "../ui/Tabs.svelte";
  import { projectActions } from "../util";
  import { autoRecalc } from "../ui/recalc.svelte";
  import Hint from "../ui/Hint.svelte";
  import { expandable } from "../ui/expandable";
  // Șarpanta pe scaune: parametri, secțiunea transversală și rezultatele pe elemente (căprior → pane → popi/contrafișe).
  import { analyzeRoof } from "../api";
  import NodeFromModel from "../nodes/NodeFromModel.svelte";
  import ChecksPanel from "../element/ChecksPanel.svelte";
  import FireForm from "../element/FireForm.svelte";
  import SnowDriftForm from "../element/SnowDriftForm.svelte";
  import DataLayout from "../ui/DataLayout.svelte";
  import DataSection from "../ui/DataSection.svelte";
  import Fold from "../ui/Fold.svelte";
  import MembersTable, { type MemberRow } from "../element/MembersTable.svelte";
  import Crumb from "../ui/Crumb.svelte";
  import Diagram from "../element/Diagram.svelte";
  import MemberForm from "../element/MemberForm.svelte";
  import PanelGirderForm from "../element/PanelGirderForm.svelte";
  import { panelGroups, panelSummary } from "../element/panel";
  import { store, seismicSite, select as openView } from "../project.svelte";
  import { newStructure, structureFromRoof } from "../structure/structure3d";
  import { setSource } from "../structure/structureLink";
  import RoofDrawing from "./RoofDrawing.svelte";
  import RoofElevation from "./RoofElevation.svelte";
  import HipPlan from "./HipPlan.svelte";
  import ValleyPlan from "./ValleyPlan.svelte";
  import GeneratedPlan from "./GeneratedPlan.svelte";
  import RoofJointsPanel from "./RoofJointsPanel.svelte";
  import { defaultCollarWall, defaultHipMember, defaultRoofJoints } from "../project.svelte";
  import FastenerForm from "../joints/FastenerForm.svelte";
  import {
    fmtNum, pct, utilClass, ROOF_ZONES,
    type Action, type AxialMember, type BeamAnalysis, type CheckResult, type MaterialEntry, type RafterJoint, type RoofAnalysis, type RoofOutline, type RoofZone, type WallPlateResult, type WallMemberResult,
    defaultFastener, eaveText,
  } from "../types";
  import { fireName } from "../types";

  let { materials }: { materials: MaterialEntry[] } = $props();

  const rs = $derived(store.project.roofs[store.view.index]);
  let analysis = $state<RoofAnalysis | null>(null);
  let error = $state("");
  let tab: "scheme" | "data" | "joints" = $state("scheme");
  let selJoint = $state(0);
  let sel = $state("rafter");
  let genView = $state<"plan" | "3d">("plan");

  // datele șarpantei pentru nodurile detaliate (aceleași ca la calcul)
  function roofSource() {
    const roof = $state.snapshot(rs.roof);
    if (roof.geometry.purlin_x === null || !roof.geometry.ridge_purlin) roof.geometry.rafter_joint = { kind: "continuous" };
    const actions = projectActions(store.project);
    return { kind: "roof" as const, input: { ...roof, actions, snow: $state.snapshot(store.project.snow), wind: $state.snapshot(store.project.wind), seismic: seismicSite(store.project) } };
  }


  autoRecalc({
    key: () => (rs ? JSON.stringify([rs.roof, store.project.actions, store.project.snow, store.project.wind, store.project.seismic]) : null),
    reset: () => {
      analysis = null;
      sel = "rafter";
    },
    run: async (stale, own) => {
      const current = rs;
      try {
        const actions = projectActions(store.project);
        const roof = $state.snapshot(current.roof);
        // înnădirea are sens doar cu pană intermediară și pană de coamă
        if (roof.geometry.purlin_x === null || !roof.geometry.ridge_purlin) roof.geometry.rafter_joint = { kind: "continuous" };
        const snow = $state.snapshot(store.project.snow), wind = $state.snapshot(store.project.wind);
        const r = await own(() => analyzeRoof(roof, actions, snow, wind, seismicSite(store.project)));
        if (stale()) return;
        analysis = r;
        error = "";
        current.lastUtil = r.max_utilization;
      } catch (e) {
        if (stale()) return;
        analysis = null;
        error = String(e);
      }
    },
  });

  // Lista elementelor calculate
  type Item = { key: string; label: string; util: number; kind: "beam" | "axial" | "plate" | "stud" | "check"; check?: { title: string; checks: CheckResult[] }; beam?: BeamAnalysis; axial?: AxialMember; plate?: WallPlateResult; stud?: WallMemberResult; actions?: Action[] };
  // utilizarea unui pop include strivirea tălpii de sub el
  const axUtil = (a: AxialMember) => Math.max(a.max_utilization, a.sill?.max_utilization ?? 0);
  const items = $derived.by<Item[]>(() => {
    if (!analysis) return [];
    const out: Item[] = analysis.rafter_right
      ? [
          { key: "rafter", label: "Căprior stânga (apa expusă la vânt)", util: analysis.rafter.max_utilization, kind: "beam", beam: analysis.rafter },
          { key: "rafter_right", label: "Căprior dreapta", util: analysis.rafter_right.max_utilization, kind: "beam", beam: analysis.rafter_right },
        ]
      : [{ key: "rafter", label: "Căprior", util: analysis.rafter.max_utilization, kind: "beam", beam: analysis.rafter }];
    if (analysis.collar) out.push({ key: "collar", label: analysis.collar.name, util: analysis.collar.max_utilization, kind: "axial", axial: analysis.collar });
    if (analysis.collar2) out.push({ key: "collar2", label: analysis.collar2.name, util: analysis.collar2.max_utilization, kind: "axial", axial: analysis.collar2 });
    if (analysis.ridge_collar) out.push({ key: "ridge_collar", label: `Clește sub popul de coamă (cel mai solicitat: popul ${analysis.ridge_collar.post + 1})`, util: analysis.ridge_collar.member.max_utilization, kind: "axial", axial: analysis.ridge_collar.member, actions: analysis.purlins[analysis.purlins.length - 1]?.analysis.actions });
    if (analysis.ridge_collar) {
      const sr = analysis.ridge_collar.rafter;
      out.push({ key: "scaun_rafter", label: "Căpriorul de la scaun (cu forța de la coamă)", util: sr.max_utilization, kind: "check",
        check: { title: `Căpriorul de la scaun · combinația lui + forța de la coamă P_d = ${fmtNum(sr.p_d)} kN (${sr.combination}) · N = ${fmtNum(sr.forces.n)} kN, M = ${fmtNum(sr.forces.m_y)} kNm`, checks: sr.report.checks } });
    }
    (analysis.wall_plates ?? []).forEach((p, i) => out.push({ key: `plate:${i}`, label: p.name, util: p.max_utilization, kind: "plate", plate: p }));
    if (analysis.collar_wall) out.push({ key: "stud", label: analysis.collar_wall.stud.name, util: analysis.collar_wall.stud.max_utilization, kind: "stud", stud: analysis.collar_wall.stud });
    analysis.purlins.forEach((p, i) => {
      out.push({ key: `purlin:${i}`, label: p.name, util: p.analysis.max_utilization, kind: "beam", beam: p.analysis });
      // din popi și contrafișe se afișează cel mai solicitat element al fiecărei pane
      for (const [kind, list, word] of [["post", p.posts, "Pop"], ["brace", p.braces, "Contrafișă"]] as const) {
        if (!list.length) continue;
        const k = list.reduce((best, a, j) => (axUtil(a) > axUtil(list[best]) ? j : best), 0);
        const a = list[k];
        out.push({ key: `${kind}:${i}:${k}`, label: `${word} – ${p.name.toLowerCase()} (cel mai solicitat din ${list.length}${kind === "post" && a.sill ? ", cu talpa" : ""})`, util: axUtil(a), kind: "axial", axial: a });
      }
    });
    out.push(...hipItems(analysis));
    return out;
  });
  // piesele șarpantei, cu utilizarea maximă din rezultate (cheile din `items`)
  const utilOf = (...prefixes: string[]) => {
    const u = items.filter((it) => prefixes.some((p) => it.key === p || it.key.startsWith(p + ":"))).map((it) => it.util);
    return u.length ? Math.max(...u) : null;
  };
  const AUTO_SLOPE = "Automat: flambaj în plan și deversare pe cea mai lungă porțiune dintre reazeme (pe pantă); din plan, pasul ciungilor. Completează doar ca să suprascrii.";
  const memberRows = $derived.by((): MemberRow[] => {
    const r = rs.roof, m = r.members;
    const out: MemberRow[] = [
      { key: "rafter", label: r.panel ? (r.panel.girder ? "Piesă a feței exterioare" : "Piesă a căpriorului panoului") : "Căprior", member: m.rafter, util: utilOf("rafter", "rafter_right", "scaun_rafter"),
        autoStability: "Automat: flambaj în plan și deversare pe cea mai lungă porțiune dintre reazeme (pe pantă); din plan, distanța dintre șipci de la „Geometrie” (fără șipci = astereală, blocat). Completează doar ca să suprascrii." },
    ];
    if (r.outline) out.push({ key: "hip_gen", label: "Căpriori de colț și de dolie", member: r.outline.hip, util: utilOf("gen"), autoStability: AUTO_SLOPE });
    if (r.valley && !r.outline) out.push({ key: "valley", label: "Căprior de dolie", member: r.valley.valley, util: utilOf("valley", "valley_jack"), autoStability: AUTO_SLOPE });
    if (r.hip && !r.outline) out.push({ key: "hip", label: "Căprior de colț", member: r.hip.hip, util: utilOf("hip", "jack", "end_rafter"), autoStability: AUTO_SLOPE });
    out.push({ key: "purlin", label: "Pane", member: m.purlin, util: utilOf("purlin", "end_purlin") });
    out.push({ key: "post", label: "Popi", member: m.post, util: utilOf("post", "hip_post1", "hip_post2", "valley_post1", "valley_post2"), stability: false });
    if (g.post_sills && m.sill) out.push({ key: "sill", label: "Talpă sub popi", note: "b = lățimea, h = înălțimea", member: m.sill, stability: false });
    if (m.wall_plate) out.push({ key: "wall_plate", label: "Cosoroabă", note: "b = lățimea pe zid", member: m.wall_plate, util: utilOf("plate"), stability: false });
    if (g.ridge_post_on_collar && g.purlin_x !== null && g.ridge_purlin && m.collar)
      out.push({ key: "collar", label: "Clește sub popul de coamă", note: "b = lățimea totală a scândurilor", member: m.collar, util: utilOf("ridge_collar"),
        autoStability: "Automat: flambaj în plan pe toată deschiderea; din plan și deversare pe jumătate (cleștele dublu prinde popul la mijloc). Completează doar ca să suprascrii." });
    if (g.collar && !g.ridge_purlin && g.ridge_hinge && m.collar) out.push({ key: "collar", label: "Clești", note: "b = lățimea totală a scândurilor", member: m.collar, util: utilOf("collar", "collar2"), stability: false });
    if (g.brace_offset !== null) out.push({ key: "brace", label: "Contrafișe", member: m.brace, util: utilOf("brace"), stability: false });
    return out;
  });
  // elementele acoperișului în patru ape
  function hipItems(a: RoofAnalysis): Item[] {
    const out: Item[] = [];
    (a.generated?.checks ?? []).forEach((c, i) => {
      out.push({ key: `gen:${i}`, label: `${c.name} · ${fmtNum(a.generated!.roof.lines[c.line].true_length)} m`, util: c.analysis.max_utilization, kind: "beam", beam: c.analysis });
      if (c.jack) out.push({ key: `gen:${i}:jack`, label: `– ciungul cel mai solicitat (${c.jack_label}; ${c.jacks.length} calculați)`, util: c.jack.max_utilization, kind: "beam", beam: c.jack });
      if (c.purlin_corner_post) out.push({ key: `gen:${i}:p1`, label: `– ${c.purlin_corner_post.name.toLowerCase()}`, util: c.purlin_corner_post.max_utilization, kind: "axial", axial: c.purlin_corner_post, actions: c.analysis.actions });
      out.push({ key: `gen:${i}:p2`, label: `– ${c.top_post.name.toLowerCase()}`, util: c.top_post.max_utilization, kind: "axial", axial: c.top_post, actions: c.analysis.actions });
      if (c.bottom_post) out.push({ key: `gen:${i}:p3`, label: `– ${c.bottom_post.name.toLowerCase()}`, util: c.bottom_post.max_utilization, kind: "axial", axial: c.bottom_post, actions: c.analysis.actions });
    });
    const v = a.valley;
    if (v) {
      out.push({ key: "valley", label: `Căprior de dolie${v.valleys > 1 ? ` (${v.valleys} dolii la fel)` : ""}`, util: v.valley.max_utilization, kind: "beam", beam: v.valley });
      if (v.jack) out.push({ key: "valley_jack", label: `Ciung de dolie cel mai solicitat (${v.jack_label}; ${v.jacks.length} calculați)`, util: v.jack.max_utilization, kind: "beam", beam: v.jack });
      if (v.purlin_corner_post) out.push({ key: "valley_post1", label: v.purlin_corner_post.name, util: v.purlin_corner_post.max_utilization, kind: "axial", axial: v.purlin_corner_post, actions: v.valley.actions });
      out.push({ key: "valley_post2", label: v.top_post.name, util: v.top_post.max_utilization, kind: "axial", axial: v.top_post, actions: v.valley.actions });
    }
    const h = a.hip;
    if (!h) return out;
    out.push({ key: "hip", label: "Căprior de colț", util: h.hip.max_utilization, kind: "beam", beam: h.hip });
    if (h.jack) out.push({ key: "jack", label: `Ciung cel mai solicitat (${h.jack_label}; ${h.jacks.length} calculați)`, util: h.jack.max_utilization, kind: "beam", beam: h.jack });
    out.push({ key: "end_rafter", label: "Căprior în mijlocul frontului", util: h.end_rafter.max_utilization, kind: "beam", beam: h.end_rafter });
    if (h.end_purlin) {
      const ep = h.end_purlin;
      out.push({ key: "end_purlin", label: ep.name, util: ep.analysis.max_utilization, kind: "beam", beam: ep.analysis });
      if (ep.posts.length) {
        const k = ep.posts.reduce((best, x, j) => (axUtil(x) > axUtil(ep.posts[best]) ? j : best), 0);
        out.push({ key: "end_post", label: `Pop – pană intermediară front (cel mai solicitat din ${ep.posts.length})`, util: axUtil(ep.posts[k]), kind: "axial", axial: ep.posts[k], actions: ep.analysis.actions });
      }
    }
    if (h.purlin_corner_post) out.push({ key: "hip_post1", label: h.purlin_corner_post.name, util: h.purlin_corner_post.max_utilization, kind: "axial", axial: h.purlin_corner_post, actions: h.hip.actions });
    out.push({ key: "hip_post2", label: h.ridge_end_post.name, util: h.ridge_end_post.max_utilization, kind: "axial", axial: h.ridge_end_post, actions: h.hip.actions });
    return out;
  }
  // orice pop / contrafișă poate fi selectat din vederea în lung
  const current = $derived.by<Item | undefined>(() => {
    const hit = items.find((i) => i.key === sel);
    if (hit || !analysis) return hit ?? items[0];
    const [kind, pi, k] = sel.split(":");
    const p = analysis.purlins[Number(pi)];
    const a = kind === "post" ? p?.posts[Number(k)] : kind === "brace" ? p?.braces[Number(k)] : undefined;
    return a ? { key: sel, label: a.name, util: axUtil(a), kind: "axial", axial: a } : items[0];
  });
  // elementele care nu trec, din toată șarpanta
  const failing = $derived.by<{ key: string; name: string; util: number }[]>(() => {
    if (!analysis) return [];
    const out: { key: string; name: string; util: number }[] = [];
    if (analysis.rafter.max_utilization > 1) out.push({ key: "rafter", name: analysis.rafter_right ? "Căprior stânga" : "Căprior", util: analysis.rafter.max_utilization });
    if (analysis.rafter_right && analysis.rafter_right.max_utilization > 1) out.push({ key: "rafter_right", name: "Căprior dreapta", util: analysis.rafter_right.max_utilization });
    if (analysis.collar && analysis.collar.max_utilization > 1) out.push({ key: "collar", name: analysis.collar.name, util: analysis.collar.max_utilization });
    if (analysis.collar2 && analysis.collar2.max_utilization > 1) out.push({ key: "collar2", name: analysis.collar2.name, util: analysis.collar2.max_utilization });
    (analysis.wall_plates ?? []).forEach((p, i) => p.max_utilization > 1 && out.push({ key: `plate:${i}`, name: p.name, util: p.max_utilization }));
    if (analysis.collar_wall && analysis.collar_wall.stud.max_utilization > 1) out.push({ key: "stud", name: analysis.collar_wall.stud.name, util: analysis.collar_wall.stud.max_utilization });
    if (analysis.ridge_collar && analysis.ridge_collar.rafter.max_utilization > 1) out.push({ key: "scaun_rafter", name: "Căpriorul de la scaun", util: analysis.ridge_collar.rafter.max_utilization });
    if (analysis.ridge_collar && analysis.ridge_collar.member.max_utilization > 1) out.push({ key: "ridge_collar", name: "Clește sub popul de coamă", util: analysis.ridge_collar.member.max_utilization });
    for (const it of hipItems(analysis)) if (it.util > 1) out.push({ key: it.key, name: it.label, util: it.util });
    (analysis.joints ?? []).forEach((j, i) => j.report.max_utilization > 1 + 1e-9 && out.push({ key: `joint:${i}`, name: j.name, util: j.report.max_utilization }));
    analysis.purlins.forEach((p, i) => {
      if (p.analysis.max_utilization > 1) out.push({ key: `purlin:${i}`, name: p.name, util: p.analysis.max_utilization });
      p.posts.forEach((a, k) => axUtil(a) > 1 && out.push({ key: `post:${i}:${k}`, name: a.name, util: axUtil(a) }));
      p.braces.forEach((a, k) => a.max_utilization > 1 && out.push({ key: `brace:${i}:${k}`, name: a.name, util: a.max_utilization }));
    });
    return out;
  });

  const beamCombo = $derived(current?.beam && current.beam.governing !== null ? current.beam.combos[current.beam.governing] : null);
  const total = $derived(current?.beam ? current.beam.parts.reduce((a, p) => a + p.projected, 0) : 0);
  const axialRes = $derived(current?.axial && current.axial.report.governing !== null ? current.axial.report.results[current.axial.report.governing] : null);
  const plateRes = $derived(current?.plate && current.plate.report.governing !== null ? current.plate.report.results[current.plate.report.governing] : null);

  const groups = $derived.by<{ title: string; checks: CheckResult[] }[]>(() => {
    if (tab === "joints") {
      const j = analysis?.joints?.[selJoint] ?? analysis?.joints?.[0];
      if (!j) return [];
      const gc = j.report.governing !== null ? j.report.cases[j.report.governing] : null;
      return [
        { title: `${j.name} · alcătuire`, checks: j.report.geometry },
        { title: gc ? `${j.name} · SLU · ${gc.name}` : j.name, checks: gc?.checks ?? [] },
      ];
    }
    if (!current) return [];
    if (current.kind === "check" && current.check) return [current.check];
    if (current.kind === "stud" && current.stud) {
      const st = current.stud;
      const d = analysis?.collar_wall?.displacement;
      const dt = d ? ` · deplasarea capului peretelui w_inst = ${fmtNum(d.w_inst)} mm, w_fin = ${fmtNum(d.w_fin)} mm (${d.combination})` : "";
      return [{ title: `${st.name} · ${st.combination} · M = ${fmtNum(st.forces.m_y)} kNm, V = ${fmtNum(st.forces.v_z)} kN${dt}`, checks: st.report.checks }];
    }
    if (current.kind === "plate" && plateRes) {
      const f = plateRes.forces;
      return [{ title: `${current.label} · SLU · ${plateRes.combination.name} · M orizontal = ${fmtNum(Math.abs(f.m_z))} kNm, M ridicare = ${fmtNum(Math.abs(f.m_y))} kNm`, checks: plateRes.report.checks }];
    }
    if (current.kind === "axial" && axialRes) {
      const out = [{ title: `${current.label} · SLU · ${axialRes.combination.name} · N = ${fmtNum(axialRes.forces.n)} kN`, checks: axialRes.report.checks }];
      const fr = current.axial?.report.fire;
      if (fr && rs?.roof.fire) out.push({ title: `Foc ${fireName(rs.roof.fire)} · ${fr.combination.name} · N = ${fmtNum(fr.forces.n)} kN · rămâne ${fmtNum(fr.report.b_fi, 0)}×${fmtNum(fr.report.h_fi, 0)} mm`, checks: fr.report.report.checks });
      const sl = current.axial?.sill;
      if (sl) out.push({ title: `Talpa de sub pop · ${sl.combination} · F = ${fmtNum(sl.force_d)} kN`, checks: sl.report.checks });
      return out;
    }
    if (current.beam && beamCombo) {
      const b = current.beam;
      const sls = b.sls.flatMap((s) => s.checks.map((c) => ({ ...c, title: `${c.title.replace(/ \(predominantă: .*\)/, "")} · ${b.parts[s.part].kind === "span" ? "deschidere" : "consolă"}` })));
      if (b.panel) return [...panelGroups(b.panel), { title: "SLS · săgeți (bara echivalentă, EI_ef)", checks: sls }];
      return [
        { title: `${current.label} · SLU · ${beamCombo.combination.name} · x = ${fmtNum(beamCombo.governing_x)} m`, checks: beamCombo.report.checks },
        { title: "SLS · săgeți", checks: sls },
        ...(b.fire ? [{ title: `Foc ${fireName(b.fire.design)} · ${b.fire.combination.name} · x = ${fmtNum(b.fire.governing_x)} m · rămâne ${fmtNum(b.fire.report.b_fi, 0)}×${fmtNum(b.fire.report.h_fi, 0)} mm`, checks: b.fire.report.report.checks }] : []),
      ];
    }
    return [];
  });

  function select(key: string) {
    if (items.some((i) => i.key === key) || key.split(":").length === 3) sel = key;
    else sel = items.find((i) => i.key.startsWith(key.split(":").slice(0, 2).join(":")))?.key ?? "rafter";
  }
  const g = $derived(rs?.roof.geometry);
  // proiectele vechi nu au secțiunea cleștilor
  $effect(() => {
    if (rs && !rs.roof.members.collar) rs.roof.members.collar = { ...$state.snapshot(rs.roof.members.brace), section: { b: 80, h: 160 } };
    if (rs && !rs.roof.members.wall_plate) rs.roof.members.wall_plate = { ...$state.snapshot(rs.roof.members.post), section: { b: 150, h: 150 } };
    if (rs && rs.roof.geometry.anchor_spacing === undefined) rs.roof.geometry.anchor_spacing = 1;
    if (rs && rs.roof.geometry.batten_spacing === undefined) rs.roof.geometry.batten_spacing = 0.35;
    if (rs && rs.roof.geometry.post_sills === undefined) rs.roof.geometry.post_sills = true;
    if (rs && !rs.roof.joints) rs.roof.joints = defaultRoofJoints();
    if (rs && !rs.roof.members.sill) rs.roof.members.sill = { ...$state.snapshot(rs.roof.members.post), section: { b: 150, h: 150 } };
  });

  // popii în poziții alese
  const customPosts = $derived(!!g?.posts);
  function setPostMode(custom: boolean) {
    if (custom) {
      const n = g.frame_bays;
      g.posts = Array.from({ length: n + 1 }, (_, i) => ({ x: Math.round(i * g.frame_spacing * 100) / 100, brace_left: g.brace_offset !== null && i > 0, brace_right: g.brace_offset !== null && i < n }));
      g.purlin_length = Math.round(n * g.frame_spacing * 100) / 100;
      g.rafter_offset ??= 0;
    } else {
      g.posts = null;
      g.purlin_length = null;
    }
  }
  function addPost() {
    const ps = g.posts!;
    const last = ps.length ? Math.max(...ps.map((p) => p.x)) : 0;
    const len = g.purlin_length ?? last;
    ps.push({ x: Math.round(Math.min(len, last + g.frame_spacing) * 100) / 100, brace_left: false, brace_right: false });
    if (g.purlin_length !== null && g.purlin_length !== undefined && ps[ps.length - 1].x > g.purlin_length) g.purlin_length = ps[ps.length - 1].x;
  }
  function togglePurlin(on: boolean) {
    g.purlin_x = on ? Math.round(g.span * 0.27 * 10) / 10 : null;
  }
  function toggleBraces(on: boolean) {
    g.brace_offset = on ? 1 : null;
  }
  const joint = $derived<RafterJoint>(g?.rafter_joint ?? { kind: "continuous" });
  function setJoint(kind: RafterJoint["kind"]) {
    if (kind === "gerber") {
      const right = g.span / 2 - (g.purlin_x ?? 0);
      g.rafter_joint = { kind, offset: Math.round(right * 0.18 * 20) / 20 };
    } else {
      g.rafter_joint = { kind };
    }
  }
  function setWind(v: string) {
    rs.roof.wind_all_zones = v === "all";
    if (v !== "all") rs.roof.wind_zone = (v || null) as RoofZone | null;
    else rs.roof.wind_zone ??= "H";
  }
  // contururi tip pentru șarpanta generată [m]
  function setSlope(o: RoofOutline, i: number, v: number | null) {
    const sl = [...(o.slopes ?? [])];
    while (sl.length < o.points.length) sl.push(null);
    sl[i] = v;
    o.slopes = sl;
  }
  function preset(id: string): [number, number][] {
    switch (id) {
      case "rect": return [[0, 0], [12, 0], [12, 9], [0, 9]];
      case "T": return [[4, 0], [10, 0], [10, 6], [14, 6], [14, 15], [0, 15], [0, 6], [4, 6]];
      case "U": return [[0, 0], [6, 0], [6, 7], [10, 7], [10, 0], [16, 0], [16, 15], [0, 15]];
      case "Z": return [[0, 0], [10, 0], [10, 8], [16, 8], [16, 16], [6, 16], [6, 8], [0, 8]];
      default: return [[0, 0], [7, 0], [7, 6], [14, 6], [14, 15], [0, 15]];
    }
  }
  function setGerber(offset: number) {
    g.rafter_joint = { kind: "gerber", offset };
  }

  // ---- deschiderea șarpantei ca structură 3D liberă ----
  const canFree = $derived(!!rs && !rs.roof.panel && !rs.roof.collar_wall);
  let freeBusy = $state(false);
  async function openAsStructure() {
    if (!rs) return;
    freeBusy = true;
    try {
      const p = store.project;
      const st = newStructure(`${rs.roof.name} · 3D`, "free");
      const notes = await structureFromRoof(st.spec, $state.snapshot(rs.roof), $state.snapshot(p.actions), $state.snapshot(p.snow), $state.snapshot(p.wind));
      setSource(p, st, "roof", rs.id, false);
      if (notes.length) st.spec.source!.notes = notes;
      (p.structures ??= []).push(st);
      openView("structure", p.structures.length - 1);
    } catch (e) {
      error = String(e);
    } finally {
      freeBusy = false;
    }
  }
</script>

{#if rs}
  <main class="center">
    <Crumb />
    <div class="title-row">
      <h1>{rs.roof.name}</h1>
      {#if canFree}<button class="outline small" disabled={freeBusy} title="Face din șarpantă o structură 3D (căpriori, căpriori de colț și dolii, pane, popi, contrafișe, clești pe axe), calculată cu element finit. Rămâne legată: se reface singură când modifici șarpanta, iar dacă ai editat-o în 3D te întreabă." onclick={openAsStructure}>Deschide ca structură 3D</button>{/if}
      <span class="muted">{rs.roof.panel ? `panouri PAECO cu cadru dublu, cap în cap la coamă · L = ${fmtNum(g.span)} m · α = ${g.slope_deg}° · module de ${fmtNum(g.rafter_spacing)} m, ${rs.roof.panel.per_face} piese pe față la îmbinare` : (rs.roof.valley ? `cu dolie (aripă de ${fmtNum(rs.roof.valley.wing_span)} m) · ` : "") + (rs.roof.hip ? `șarpantă în 4 ape · ${fmtNum(g.span)} × ${fmtNum(rs.roof.hip.length)} m · α = ${g.slope_deg}°${rs.roof.hip.end_slope_deg !== null ? `, fronturi ${rs.roof.hip.end_slope_deg}°` : ""} · interax căpriori ${fmtNum(g.rafter_spacing)} m` : `șarpantă pe scaune · L = ${fmtNum(g.span)} m · α = ${g.slope_deg}° · interax căpriori ${fmtNum(g.rafter_spacing)} m`)}</span>
    </div>
    <Tabs bind:value={tab} tabs={[{ id: "scheme", label: "Rezultate" }, { id: "data", label: "Date" }, { id: "joints", label: `Îmbinări (${analysis?.joints?.length ?? 0})` }]} />
    {#if error}<p class="bad">{error}</p>{/if}

    {#if tab === "joints"}
      {#if rs.roof.joints}
        <RoofJointsPanel bind:joints={rs.roof.joints} results={analysis?.joints ?? []} bind:selected={selJoint} rafterJoint={joint} collar={!!(g.collar && !g.ridge_purlin && g.ridge_hinge)} ridgeHinge={!g.ridge_purlin && g.ridge_hinge}
          slope={g.slope_deg} rafterH={rs.roof.members.rafter.section.h} plate={rs.roof.members.wall_plate?.section} purlin={rs.roof.members.purlin.section} />
      {/if}
      <NodeFromModel source={() => roofSource()} />
    {:else if tab === "scheme"}
      {#if rs.roof.hip && !rs.roof.outline}
        <figure class="panel" use:expandable>
          <figcaption class="muted small">Plan acoperiș în 4 ape: căpriorii de colț (gros), ciungii (cel mai solicitat colorat), căpriorul din mijlocul frontului, pana intermediară (linie întreruptă). Click pe un element pentru verificări.</figcaption>
          <HipPlan g={g} hip={rs.roof.hip} result={analysis?.hip ?? null} selected={sel} onselect={select} />
          {#if analysis?.hip}
            {@const h = analysis.hip}
            <p class="small muted">Coama la {fmtNum(h.height)} m peste cosoroabe, lungă de {fmtNum(h.ridge_length)} m · frontul: proiecție {fmtNum(h.end_run)} m, pantă {fmtNum(h.end_slope_deg)}° · căpriorul de colț: {fmtNum(h.hip_plan_length)} m în plan ({fmtNum(h.hip_plan_angle_deg)}° față de peretele lung), {fmtNum(h.hip_true_length)} m real cu streașina, pantă {fmtNum(h.hip_slope_deg)}°{#if h.purlin_length_long !== null} · pana intermediară între colțuri: {fmtNum(h.purlin_length_long)} m pe apa lungă, {fmtNum(h.purlin_length_end ?? 0)} m pe front{/if}.</p>
          {/if}
        </figure>
      {/if}
      {#if rs.roof.outline && analysis?.generated}
        <figure class="panel" use:expandable>
          <figcaption class="muted small">Șarpanta generată pe contur (fiecare perete cu panta lui; la pante egale muchiile sunt la 45° la colțuri drepte).
            <button class="link" onclick={() => (genView = genView === "plan" ? "3d" : "plan")}>{genView === "plan" ? "Vedere 3D" : "Plan"}</button></figcaption>
          <GeneratedPlan result={analysis.generated} selected={sel} onselect={select} view={genView} />
          {#if analysis.generated.unchecked.length}<Hint>{analysis.generated.unchecked.length} muchii înclinate sunt prea scurte ca să fie calculate separat.</Hint>{/if}
          {#if analysis.generated.checks.some((c) => c.bottom_post)}<Hint>Muchiile care pornesc din interiorul acoperișului se calculează pe porțiunea lor reală, cu ciungii luați lungi până la pereți (acoperitor) și cu un pop sub capătul de jos; dacă acolo reazemă pe altă muchie, forța din pop trebuie adăugată ei.</Hint>{/if}
          <Hint>Căpriorul curent, penele și popii de mai jos sunt pentru apa cea mai solicitată dintre cele mai adânci de fiecare pantă ({fmtNum(analysis.generated.rafter_depth ?? analysis.generated.roof.max_depth)} m la {fmtNum(analysis.generated.rafter_slope_deg ?? analysis.generated.roof.slope_deg)}°, deschidere echivalentă {fmtNum(2 * (analysis.generated.rafter_depth ?? analysis.generated.roof.max_depth))} m).</Hint>
        </figure>
      {/if}
      {#if rs.roof.valley && !rs.roof.outline}
        <figure class="panel" use:expandable>
          <figcaption class="muted small">Plan dolie: căpriorul de dolie (gros, la 45°), ciungii de dolie (cel mai solicitat colorat), coamele. Click pe un element pentru verificări.</figcaption>
          <ValleyPlan g={g} v={rs.roof.valley} result={analysis?.valley ?? null} selected={sel} onselect={select} />
          {#if analysis?.valley}
            {@const v = analysis.valley}
            <p class="small muted">Coama aripii la {fmtNum(v.wing_height)} m peste cosoroabe · căpriorul de dolie: {fmtNum(v.plan_length)} m în plan (45°), {fmtNum(v.true_length)} m real, pantă {fmtNum(v.slope_deg)}°.</p>
          {/if}
        </figure>
      {/if}
      <figure class="panel" use:expandable>
        <figcaption class="muted small">Secțiune transversală (contrafișele sunt în lungul penei, nu apar în secțiune). Click pe un element pentru detalii.</figcaption>
        <RoofDrawing g={g} {analysis} selected={sel} onselect={select} />
      </figure>
      {#if analysis}
        {#each analysis.purlins as p, i}
          <figure class="panel" use:expandable>
            <figcaption class="muted small">Vedere în lung · {p.name.toLowerCase()} (căpriori la {fmtNum(g.rafter_spacing)} m). Click pe pop sau contrafișă pentru verificări.</figcaption>
            <RoofElevation layout={analysis.layout} purlin={p} index={i} height={p.posts[0]?.length ?? 2} selected={sel} onselect={select} />
          </figure>
        {/each}
        {#if analysis.thrust}
          <p class="small">
            Împingerea la cosoroabe (SLU): <strong class="mono">H<sub>d</sub> = {fmtNum(Math.abs(analysis.thrust.design_max))} kN pe căprior = {fmtNum(Math.abs(analysis.thrust.design_per_m))} kN/m</strong>
            <span class="muted">({analysis.thrust.combination}{analysis.thrust.design_max < 0 ? ", spre interior" : ""}).</span>
            {#if !g.collar}<span class="muted">Fără clești, o preiau cosoroabele și ancorele lor (vezi „Cosoroabă” în listă), apoi pereții.</span>{/if}
          </p>
        {/if}
        {#if failing.length}
          <p class="bad">Nu trec: {#each failing as f, i}{i ? ", " : ""}<button class="link" onclick={() => { if (f.key.startsWith("joint:")) { selJoint = Number(f.key.slice(6)); tab = "joints"; } else sel = f.key; }}>{f.name} ({pct(f.util)})</button>{/each}</p>
        {:else}
          <p class="ok small">Toate elementele șarpantei trec.</p>
        {/if}
      {/if}
      {#if !analysis}
        <p class="muted">Se calculează…</p>
      {:else}
        <table class="input roof-items">
          <thead><tr><th>Element</th><th>Utilizare</th><th></th></tr></thead>
          <tbody>
            {#each items as it}
              <tr class:active={current?.key === it.key}>
                <td><button class="link" onclick={() => (sel = it.key)}>{it.label}</button></td>
                <td class="mono {utilClass(it.util)}">{pct(it.util)}</td>
                <td class="muted small">
                  {#if it.axial}L = {fmtNum(it.axial.length)} m{:else if it.beam}{it.beam.combos.length} combinații{/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>

        {#if current?.beam && beamCombo}
          <h3 class="sub">{current.label} · combinația determinantă {beamCombo.combination.name}</h3>
          <div class="reactions mono small">
            {#each beamCombo.reactions as r, i}<span>R{i + 1} = {fmtNum(r.fz)} kN</span>{/each}
          </div>
          {#if current.beam.panel}
            <Hint>Panou Vierendeel: {panelSummary(current.beam.panel)}. Diagramele sunt ale barei echivalente (tot modulul); tălpile, traversele și nodurile se verifică cu eforturile deduse din ele.</Hint>
            <table class="input small">
              <thead><tr><th>Piesă</th><th>Combinația</th><th>Utilizare</th></tr></thead>
              <tbody>
                {#each panelGroups(current.beam.panel) as pg}<tr><td>{pg.title.split(" · ")[0]}</td><td class="muted mono">{pg.title.split(" · ").slice(1).join(" · ")}</td><td class="mono {utilClass(pg.util)}">{pct(pg.util)}</td></tr>{/each}
              </tbody>
            </table>
          {/if}
          <div class="diagrams">
            <Diagram title="M" unit="kNm" invert color="#1d5fa8" fill="#dde9f7" {total} supports={current.beam.support_x}
              series={beamCombo.diagrams.map((d) => d.map((p) => ({ x: p.x, y: p.m })))} />
            <Diagram title="V" unit="kN" color="#b85c1a" fill="#fde7d6" {total} supports={current.beam.support_x}
              series={beamCombo.diagrams.map((d) => d.map((p) => ({ x: p.x, y: p.v })))} />
          </div>
        {#if current?.key === "hip" && analysis.hip}
          {@const h = analysis.hip}
          <table class="input mono small">
            <thead><tr><th>Reazemul căpriorului de colț</th><th>x în plan [m]</th><th>Forțe verticale caracteristice pe acțiuni [kN]</th></tr></thead>
            <tbody>
              {#each h.hip_supports as sp}<tr><td>{sp.name}</td><td>{fmtNum(sp.x)}</td><td>{#each sp.v_per_action as v, a}{a ? " · " : ""}{h.hip.actions[a]?.name ?? `A${a + 1}`}: {fmtNum(v)}{/each}</td></tr>{/each}
            </tbody>
          </table>
          <Hint>Căpriorul de colț primește reacțiunile verticale ale ciungilor de pe ambele ape (pe fiecare acțiune), ca forțe concentrate, plus greutatea proprie. Reazemă în colțul pereților, în colțul penelor intermediare și la capătul coamei. Din planul lui e ținut de ciungi; componentele orizontale ale ciungilor se neglijează (se echilibrează între cele două ape la încărcări gravitaționale).</Hint>
        {/if}
        {#if current?.key.startsWith("gen:") && current.key.split(":").length === 2 && analysis.generated}
          {@const c = analysis.generated.checks[Number(current.key.split(":")[1])]}
          {#if c}
            <table class="input mono small">
              <thead><tr><th>Reazem</th><th>x în plan [m]</th><th>Forțe verticale caracteristice pe acțiuni [kN]</th></tr></thead>
              <tbody>
                {#each c.supports as sp}<tr><td>{sp.name}</td><td>{fmtNum(sp.x)}</td><td>{#each sp.v_per_action as f, a}{a ? " · " : ""}{c.analysis.actions[a]?.name ?? `A${a + 1}`}: {fmtNum(f)}{/each}</td></tr>{/each}
              </tbody>
            </table>
            <table class="input mono small">
              <thead><tr><th>Ciung</th><th>De la colț [m]</th><th>Lungime în plan [m]</th><th>Pe pană</th><th>Utilizare</th></tr></thead>
              <tbody>
                {#each c.jacks as j}<tr><td>apa {j.end_face ? "2" : "1"}</td><td>{fmtNum(j.pos)}</td><td>{fmtNum(j.run)}</td><td>{j.on_purlin ? "da" : "nu"}</td><td class={utilClass(j.max_utilization)}>{pct(j.max_utilization)}</td></tr>{/each}
              </tbody>
            </table>
          {/if}
        {/if}
        {#if current?.key === "valley" && analysis.valley}
          {@const v = analysis.valley}
          <table class="input mono small">
            <thead><tr><th>Reazemul căpriorului de dolie</th><th>x în plan [m]</th><th>Forțe verticale caracteristice pe acțiuni [kN]</th></tr></thead>
            <tbody>
              {#each v.supports as sp}<tr><td>{sp.name}</td><td>{fmtNum(sp.x)}</td><td>{#each sp.v_per_action as f, a}{a ? " · " : ""}{v.valley.actions[a]?.name ?? `A${a + 1}`}: {fmtNum(f)}{/each}</td></tr>{/each}
            </tbody>
          </table>
          <Hint>Căpriorul de dolie primește capetele de jos ale ciungilor de dolie de pe ambele ape (aripa și acoperișul principal), pe fiecare acțiune, plus greutatea proprie. Pentru aceste reacțiuni ciungul se ia articulat pe pană (acoperitor pentru dolie). Reazemă în colțul interior al pereților, în colțul penelor și la capătul coamei aripii.</Hint>
        {/if}
        {#if current?.key === "valley_jack" && analysis.valley}
          <table class="input mono small">
            <thead><tr><th>Ciung de dolie</th><th>De la colț [m]</th><th>Dolie → coamă [m]</th><th>Pe pană</th><th>Utilizare</th></tr></thead>
            <tbody>
              {#each analysis.valley.jacks as j}<tr><td>{j.end_face ? "aripă" : "apa principală"}</td><td>{fmtNum(j.pos)}</td><td>{fmtNum(j.run)}</td><td>{j.on_purlin ? "da" : "nu"}</td><td class={utilClass(j.max_utilization)}>{pct(j.max_utilization)}</td></tr>{/each}
            </tbody>
          </table>
        {/if}
        {#if current?.key === "jack" && analysis.hip}
          <table class="input mono small">
            <thead><tr><th>Ciung</th><th>De la colț [m]</th><th>Proiecție [m]</th><th>Pe pană</th><th>Utilizare</th></tr></thead>
            <tbody>
              {#each analysis.hip.jacks as j}<tr><td>{j.end_face ? "front" : "apa lungă"}</td><td>{fmtNum(j.pos)}</td><td>{fmtNum(j.run)}</td><td>{j.on_purlin ? "da" : "nu"}</td><td class={utilClass(j.max_utilization)}>{pct(j.max_utilization)}</td></tr>{/each}
            </tbody>
          </table>
          <Hint>Fiecare ciung e un căprior cu lungimea lui, pe cosoroabă, pe pana intermediară (dacă trece peste ea) și sus pe căpriorul de colț. Cu „toate zonele” la vânt, ciungii, căpriorii și căpriorul de colț se verifică pe zonele acoperișului în patru ape (CR 1-1-4 Tabel 4.5, F … N; la ciungi și fâșiile L, J de lângă muchie); cu o singură zonă aleasă, se ia zona aceea.</Hint>
        {/if}
        {#if current?.key.startsWith("purlin:") && analysis.purlins[Number(current.key.split(":")[1])]?.lateral}
          {@const lat = analysis.purlins[Number(current.key.split(":")[1])].lateral!}
          <Hint>Pana preia și forța orizontală de la căpriori: H<sub>d</sub> = {fmtNum(lat.h_d)} kN pe căprior, verificată la încovoiere oblică (pe orizontală pana reazemă doar pe popi).
            Forța orizontală de calcul la capul popilor: {#each lat.post_top_d as f, i}{i ? " · " : ""}pop {i + 1}: {fmtNum(f)} kN{/each}; trebuie preluată cu clești sau contrafișe transversale.</Hint>
        {/if}
        {#if (current?.key === "rafter" || current?.key === "rafter_right") && analysis.rafter_wind.length}
          {@const f = beamCombo?.combination.factors ?? []}
          <h3 class="sub">Vânt pe căprior, toate pozițiile (CR 1-1-4{analysis.wind_e ? `, e = ${fmtNum(analysis.wind_e.e0)} m la 0°, ${fmtNum(analysis.wind_e.e90)} m la 90°` : ""})</h3>
          <table class="input wind-cases mono small">
            <thead><tr><th>Poziția căpriorului</th><th>Zone pe căprior (x pe orizontală de la streașină)</th><th>w suctiune [kN/m]</th><th>w presiune [kN/m]</th></tr></thead>
            <tbody>
              {#each analysis.rafter_wind as c}
                {@const gov = [c.action_pressure, c.action_suction, ...(c.actions_mixed ?? [])].some((a) => a !== null && (f[a] ?? 0) !== 0)}
                <tr class:active={gov}>
                  <td>{c.label}{gov ? " · determinantă" : ""}</td>
                  <td>{#each c.strips as s, i}{i ? " · " : ""}{s.zone} {fmtNum(s.x1)}–{fmtNum(s.x2)} m{/each}{#if c.eave}{" · "}{eaveText(c.eave)}{/if}{#if c.strips_right?.length}<br />dreapta: {#each c.strips_right as s, i}{i ? " · " : ""}{s.zone} {fmtNum(s.x1)}–{fmtNum(s.x2)} m{/each}{#if c.eave_right}{" · "}{eaveText(c.eave_right)}{/if}{/if}</td>
                  <td>{c.strips.map((s) => fmtNum(s.q_suction)).join(" / ")}{c.eave ? ` / streașină ${fmtNum(c.eave.q_suction)}` : ""}</td>
                  <td>{c.action_pressure === null ? "–" : c.strips.map((s) => fmtNum(s.q_pressure)).join(" / ") + (c.eave ? ` / streașină ${fmtNum(c.eave.q_pressure)}` : "")}</td>
                </tr>
              {/each}
            </tbody>
          </table>
          {#if analysis.rafter_wind.some((c) => c.eave)}<Hint>Pe fața de jos a streașinii vântul apasă ca pe peretele de lângă ea (CR 1-1-4, 4.2.1(4)), în locul presiunii interioare. Valoarea „streașină” se adună la zona de deasupra; negativ înseamnă că ridică. La suctiune, efectul favorabil (peretele cu sucțiune trage streașina în jos) nu se ia în calcul.</Hint>{/if}
          {#if !analysis.wind_e}<Hint>Fără dimensiunile clădirii („Date proiect”), fiecare zonă se pune pe tot căpriorul, ceea ce e acoperitor.</Hint>{/if}
        {/if}
        {:else if current?.plate}
          {@const p = current.plate}
          <h3 class="sub">{p.name} · {fmtNum(p.length)} m, {p.anchors} ancore la {fmtNum(p.anchor_spacing)} m</h3>
          <table class="input mono small">
            <thead><tr><th>Valori de calcul (SLU, CR 0)</th><th>Pe căprior</th><th>Pe ancoră</th></tr></thead>
            <tbody>
              <tr><td>Apăsare pe cosoroabă (strivire sub căprior)</td><td>{fmtNum(p.press_d)} kN</td><td class="muted">pe zid</td></tr>
              <tr><td>Forță orizontală (împingere, vânt)</td><td>{fmtNum(p.horizontal_d)} kN</td><td>{fmtNum(p.anchor_shear_d)} kN forfecare</td></tr>
              <tr><td>Ridicare (suctiune)</td><td>{fmtNum(p.uplift_d)} kN</td><td>{fmtNum(p.anchor_tension_d)} kN smulgere</td></tr>
              {#if p.scaun}
                <tr><td>La căpriorul scaunului (pop de coamă pe clește): apăsare / orizontal</td><td>{fmtNum(p.scaun.press_d)} / {fmtNum(p.scaun.horizontal_d)} kN</td><td class="muted">inclus mai sus</td></tr>
              {/if}
            </tbody>
          </table>
          {#if p.scaun}<Hint>Căpriorul scaunului duce în plus forța de la popul de coamă prin cadrul scaunului, cu căpriorii articulați pe ambele cosoroabe (acoperitor pentru împingere): {fmtNum(analysis.ridge_collar?.wall_h_unit ?? 0)} kN spre exterior și {fmtNum(analysis.ridge_collar?.wall_v_unit ?? 0)} kN în jos pe 1 kN la coamă. Forța în plus se pune în poziția cea mai defavorabilă pe cosoroabă și toată pe o ancoră.</Hint>{/if}
          <Hint>Cosoroaba reazemă continuu pe zid la apăsare. Forțele orizontale și ridicarea le preiau doar ancorele, așa că pe aceste direcții ea lucrează ca grindă continuă pe ancore (încovoiere oblică, EC5 6.1.6). Ancorele (buloane, conexpanduri) se verifică la etapa de îmbinări, cu forțele de mai sus.</Hint>
          <Hint>Forțe caracteristice de la un căprior, pe acțiuni:
            {#each p.h_per_action as h, a}{a ? " · " : ""}{(current.key === "plate:1" && analysis.rafter_right ? analysis.rafter_right : analysis.rafter).actions[a]?.name ?? `A${a + 1}`}: H = {fmtNum(h)}, V = {fmtNum(p.v_per_action[a])} kN{/each}
          </Hint>
        {:else if current?.axial && axialRes}
          <h3 class="sub">{current.label} · N<sub>d</sub> = {fmtNum(axialRes.forces.n)} kN ({axialRes.combination.name}) · L = {fmtNum(current.axial.length)} m</h3>
          {#if current.key === "ridge_collar" && analysis.ridge_collar}
            {@const rc = analysis.ridge_collar}
            <Hint>Cadrul scaunului (căpriorii perechii de la scaun, cleștele prins de ei la {fmtNum(rc.span)} m deschidere, popul de coamă pe mijlocul lui): din 1 kN pus la coamă, popul duce {fmtNum(rc.post_share * 100, 0)}% (încovoaie cleștele, M = {fmtNum(rc.m_unit, 3)} kNm), iar restul coboară prin căpriori, cu cleștele ca tirant (N = {fmtNum(rc.n_unit, 3)} kN întindere). Căpriorii scaunului primesc o compresiune în plus de {fmtNum(Math.abs(rc.rafter_n_unit), 3)} kN pe 1 kN; prinderea cleștelui de căpriori trebuie să ducă forța N. Cosoroaba din dreapta e luată liberă orizontal (împingerea o ia cleștele).</Hint>
          {/if}
          <Hint>Forțe caracteristice pe acțiuni:
            {#each current.axial.n_per_action as n, a}{a ? " · " : ""}{(current.actions ?? (analysis.purlins[Number(current.key.split(":")[1])]?.analysis ?? analysis.rafter).actions)[a]?.name ?? `A${a + 1}`}: {fmtNum(n)} kN{/each}
          </Hint>
        {/if}
      {/if}
    {:else}
      <DataLayout sections={[{ id: "roof-geo", label: "Tip și geometrie" }, { id: "roof-members", label: "Piese", count: memberRows.length }, { id: "roof-loads", label: "Încărcări" }, { id: "roof-opt", label: "Forme speciale și opțiuni" }]}>
        <DataSection id="roof-geo" n={1} title="Tip și geometrie">
        <fieldset>
          <legend>Geometrie</legend>
          <div class="grid">
            <label><span>Nume</span><input bind:value={rs.roof.name} /></label>
            <label><span>Deschidere între cosoroabe [m]</span><input type="number" step="0.1" min="1" bind:value={g.span} /></label>
            <label><span>Pantă [°]</span><input type="number" step="1" min="0" max="75" bind:value={g.slope_deg} /></label>
            <label><span>Streașină (pe orizontală) [m]</span><input type="number" step="0.1" min="0" bind:value={g.overhang} /></label>
            <label><span>{rs.roof.panel ? "Lățimea modulului [m]" : "Interax căpriori [m]"}</span><input type="number" step="0.05" min="0.3" bind:value={g.rafter_spacing} /></label>
            {#if rs.roof.panel}<label><span>Piese pe față la îmbinarea modulelor</span><input type="number" step="1" min="1" max="3" bind:value={rs.roof.panel.per_face} /></label>{/if}
            <label><span>Distanța dintre șipci [m] (gol = astereală)</span><input type="number" step="0.05" min="0.1" bind:value={g.batten_spacing} /></label>
            <label><span>Distanța între ancorele cosoroabei [m]</span><input type="number" step="0.1" min="0.3" bind:value={g.anchor_spacing} /></label>
          </div>
          <div class="grid">
            <label class="inline"><input type="checkbox" checked={g.purlin_x !== null} onchange={(e) => togglePurlin(e.currentTarget.checked)} /> Pane intermediare</label>
            {#if g.purlin_x !== null}<label><span>Pana intermediară, de la cosoroabă [m]</span><input type="number" step="0.1" min="0.3" bind:value={g.purlin_x} /></label>
              <label class="inline" title="Căpriorii chertați și bătuți în cuie pe pană: pana preia și forța orizontală (încovoiere oblică), iar capetele popilor trebuie ținute transversal cu clești sau contrafișe transversale. Nebifat: pana preia doar vertical și tot orizontalul merge în cosoroabă (acoperitor pentru cosoroabă)."><input type="checkbox" bind:checked={g.rafters_fixed_on_purlins} /> Căpriorii fixați pe pana intermediară (preia și orizontal)</label>{/if}
            <label class="inline"><input type="checkbox" bind:checked={g.ridge_purlin} /> Pană de coamă</label>
          </div>
          {#if g.purlin_x !== null && g.ridge_purlin}
            <div class="grid">
              <label><span>Căpriorul la pana intermediară</span>
                <select value={joint.kind} onchange={(e) => setJoint(e.currentTarget.value as RafterJoint["kind"])}>
                  <option value="continuous">dintr-o bucată (continuu)</option>
                  <option value="over_purlin">înnădit pe pană (articulație pe reazem)</option>
                  <option value="gerber">articulație Gerber în deschidere</option>
                  <option value="overlap">petrecut / eclisat peste pană (continuu)</option>
                </select>
              </label>
              {#if joint.kind === "gerber"}
                <label><span>Articulația, de la pană pe orizontală [m] (+ spre coamă, − spre cosoroabă)</span><input type="number" step="0.05" value={joint.offset} oninput={(e) => setGerber(Number(e.currentTarget.value))} /></label>
              {/if}
            </div>
            {#if joint.kind === "gerber"}<Hint>Uzual la 0,15…0,2 din deschidere față de pană; acolo momentul din căprior e mic, iar înnădirea preia în principal forfecare.</Hint>{/if}
            {#if joint.kind === "overlap"}<Hint>Petrecerea transmite moment, deci căpriorul se calculează continuu. Verificarea îmbinării (tije, eclise) vine în etapa 5.</Hint>{/if}
          {/if}
          {#if !g.ridge_purlin}
            <div class="grid">
              <label><span>Căpriorii la coamă</span>
                <select value={g.ridge_hinge ? "hinge" : "free"} onchange={(e) => { g.ridge_hinge = e.currentTarget.value === "hinge"; if (!g.ridge_hinge) g.collar = false; }}>
                  <option value="hinge">articulați între ei (se sprijină unul pe altul)</option>
                  <option value="free">liberi (consolă, acoperitor)</option>
                </select>
              </label>
              {#if g.ridge_hinge}
                <label class="inline"><input type="checkbox" bind:checked={g.collar} onchange={() => { if (g.collar && g.purlin_x === null && g.collar_height == null) g.collar_height = Math.round(g.span / 2 * Math.tan(g.slope_deg * Math.PI / 180) * 0.5 * 10) / 10; }} /> Clești</label>
                {#if g.collar}
                  <label><span>Cota cleștilor față de cosoroabă [m]{g.purlin_x !== null ? " (gol = la pană)" : ""}; 0 = din perete în perete</span><input type="number" step="0.1" min="0" bind:value={g.collar_height} /></label>
                  <label><span>Al doilea rând de clești: cota față de cosoroabă [m] (gol = fără)</span><input type="number" step="0.1" min="0" value={g.collar2_height ?? ""} onchange={(e) => (g.collar2_height = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))} /></label>
                {/if}
              {/if}
            </div>
            {#if g.ridge_hinge && g.collar && g.collar_height === 0}
              <fieldset>
                <legend>Cleștele prins în montanții pereților</legend>
                <label class="inline"><input type="checkbox" checked={!!rs.roof.collar_wall} onchange={(e) => (rs.roof.collar_wall = e.currentTarget.checked ? defaultCollarWall() : null)} /> Cleștele e sub talpa de sus, prins de montanți (împingerea coboară prin montant)</label>
                {#if rs.roof.collar_wall}
                  {@const cw = rs.roof.collar_wall}
                  <div class="grid">
                    <label><span>Înălțimea montantului [m]</span><input type="number" step="0.05" min="0.3" bind:value={cw.stud_height} /></label>
                    <label><span>Cleștele sub talpa de sus [m]</span><input type="number" step="0.05" min="0.05" bind:value={cw.depth} /></label>
                    <label><span>Tije montant → talpa de sus</span><input type="number" step="1" min="1" bind:value={cw.top_count} /></label>
                    <label><span>Tije clește → montant (la fiecare clește)</span><input type="number" step="1" min="1" bind:value={cw.collar_count} /></label>
                    <label><span>Frecare talpă–montant μ (0 = fără)</span><input type="number" step="0.05" min="0" max="0.6" bind:value={cw.friction} /></label>
                  </div>
                  <MemberForm bind:member={cw.stud} {materials} legend="Montantul (grupul de la un modul; h = pe grosimea peretelui)" stability={false} bearing={false} />
                  <MemberForm bind:member={cw.top_plate} {materials} legend="Talpa de sus (h = grosimea străpunsă de tije)" stability={false} bearing={false} />
                  <FastenerForm bind:fastener={cw.top_fastener} kinds={["screw", "nail_ring", "nail_smooth"]} />
                  <label class="inline"><input type="checkbox" checked={!!cw.second_plate} onchange={(e) => (cw.second_plate = e.currentTarget.checked ? { thickness: 50, fastener: { ...defaultFastener("screw"), d: 6, length: 160 }, count: 2 } : null)} /> Talpa a doua, continuă, cu tije lungi prin ambele tălpi până în montant (cale în paralel; H se împarte după n·K<sub>ser</sub>)</label>
                  {#if cw.second_plate}
                    <div class="grid">
                      <label><span>Grosimea tălpii a doua [mm]</span><input type="number" step="5" min="10" bind:value={cw.second_plate.thickness} /></label>
                      <label><span>Tije lungi pe grupul de montanți</span><input type="number" step="1" min="1" bind:value={cw.second_plate.count} /></label>
                    </div>
                    <FastenerForm bind:fastener={cw.second_plate.fastener} kinds={["screw", "nail_ring", "nail_smooth"]} />
                  {/if}
                  <FastenerForm bind:fastener={cw.collar_fastener} kinds={["screw", "bolt", "nail_ring"]} />
                  <Hint>Montantul e articulat jos și primește împingerea H sus; cleștele îl ține la e sub talpa de sus. Rezultă M = H·e în montant, iar forța din clește crește la H·L/(L−e). Tijele din capul montantului lucrează în lemn de capăt (capacitate laterală 1/3); frecarea μ·V_G (doar permanentă, talpa dublată și căpriorul apasă peste prindere) se scade din H la aceste tije. Compresiunea din montant se verifică la perete.</Hint>
                {/if}
              </fieldset>
            {/if}
            {#if g.ridge_hinge}
              <Hint>Cele două ape se calculează împreună: căpriorii se împing la coamă, iar la bază apare o împingere orizontală. {g.collar ? "Cleștii o preiau ca întindere (sau compresiune la vânt) și se verifică la EC5." : "Fără clești, împingerea merge în cosoroabe și pereți; valoarea ei apare la rezultate."} Vântul bate din stânga; zăpada are și cazul (ii), cu 0,5·μ pe apa din stânga.</Hint>
            {:else}
              <Hint>Capătul de sus al căpriorului e liber (consolă), ceea ce e acoperitor pentru moment.</Hint>
            {/if}
          {/if}
          <h4>Scaune (popi) și contrafișe</h4>
          <div class="grid">
            <label><span>Popii</span>
              <select value={customPosts ? "custom" : "equal"} onchange={(e) => setPostMode(e.currentTarget.value === "custom")}>
                <option value="equal">la distanțe egale</option>
                <option value="custom">în poziții alese</option>
              </select>
            </label>
            {#if !customPosts}
              <label><span>Distanța între popi [m]</span><input type="number" step="0.1" min="0.5" bind:value={g.frame_spacing} /></label>
              <label><span>Număr de deschideri ale penei</span><input type="number" step="1" min="1" max="20" bind:value={g.frame_bays} /></label>
            {:else}
              <label><span>Lungimea penei [m]</span><input type="number" step="0.1" min="0.5" bind:value={g.purlin_length} /></label>
              <label><span>Primul căprior, de la capătul penei [m]</span><input type="number" step="0.05" min="0" bind:value={g.rafter_offset} /></label>
            {/if}
            <label class="inline"><input type="checkbox" checked={g.brace_offset !== null} onchange={(e) => toggleBraces(e.currentTarget.checked)} /> Contrafișe</label>
            {#if g.brace_offset !== null}
              <label><span>Vârful contrafișei, de la pop [m]</span><input type="number" step="0.1" min="0.2" bind:value={g.brace_offset} /></label>
              <label><span>Unghiul contrafișei [°]</span><input type="number" step="5" min="20" max="70" bind:value={g.brace_angle_deg} /></label>
            {/if}
            {#if g.purlin_x !== null}<label><span>Înălțime pop pană intermediară [m] (gol = din pantă)</span><input type="number" step="0.1" bind:value={g.post_height_purlin} /></label>{/if}
            {#if g.ridge_purlin && g.purlin_x !== null}<label class="inline" title="Scaun dublu cu pop central: cleștele orizontal leagă capetele popilor penelor intermediare, iar popul de coamă stă pe el, la mijloc"><input type="checkbox" bind:checked={g.ridge_post_on_collar} /> Popul de coamă stă pe clești (la nivelul penelor intermediare)</label>{/if}
            {#if g.ridge_post_on_collar && g.purlin_x !== null && g.ridge_purlin}<label><span>Cleștele deasupra axei penei [m] (gol = automat)</span><input type="number" step="0.01" min="0.02" value={g.ridge_collar_offset ?? ""} onchange={(e) => (g.ridge_collar_offset = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))} /></label>{/if}
            {#if g.ridge_purlin && !(g.ridge_post_on_collar && g.purlin_x !== null)}<label><span>Înălțime pop coamă [m] (gol = din pantă)</span><input type="number" step="0.1" bind:value={g.post_height_ridge} /></label>{/if}
          </div>
          {#if g.posts}
            <table class="input posts-table">
              <thead><tr><th>Pop</th><th>Poziția în lungul penei [m]</th><th>Contrafișă stânga</th><th>Contrafișă dreapta</th><th></th></tr></thead>
              <tbody>
                {#each g.posts as p, i}
                  <tr>
                    <td>{i + 1}</td>
                    <td><input type="number" step="0.1" min="0" bind:value={p.x} /></td>
                    <td><input type="checkbox" bind:checked={p.brace_left} disabled={g.brace_offset === null} /></td>
                    <td><input type="checkbox" bind:checked={p.brace_right} disabled={g.brace_offset === null} /></td>
                    <td><button class="link" onclick={() => g.posts!.splice(i, 1)} disabled={g.posts.length <= 2}>șterge</button></td>
                  </tr>
                {/each}
              </tbody>
            </table>
            <button class="ghost" onclick={addPost}>+ Pop</button>
            <Hint>Popii și contrafișele sunt aceiași pentru pana intermediară și pentru cea de coamă (un scaun = un cadru transversal). Fiecare căprior descarcă în pană ca forță concentrată, deci contează unde cad căpriorii față de popi. Ce depășește primul și ultimul pop lucrează în consolă.</Hint>
          {/if}
        </fieldset>

        </DataSection>

        <DataSection id="roof-members" n={2} title="Piese">
          <MembersTable rows={memberRows} {materials} />
          <Hint>Deschide un rând pentru material, clasa de exploatare și stabilitate. Utilizarea e cea mai mare din verificările piesei (din fila Rezultate).</Hint>
        </DataSection>

        <DataSection id="roof-loads" n={3} title="Încărcări">
        <fieldset>
          <legend>Încărcări</legend>
          <div class="grid">
            <label><span>Învelitoare + astereală + șipci [kN/m², pe pantă]</span><input type="number" step="0.05" min="0" bind:value={rs.roof.dead_load} /></label>
            <label class="inline"><input type="checkbox" bind:checked={rs.roof.auto_snow} /> Zăpadă din proiect (CR 1-1-3)</label>
            {#if rs.roof.auto_snow && g.overhang > 0}<label class="inline" title="CR 1-1-3 6.3: se = k·s²/γ la capătul streașinii; se ia în calcul de regulă peste 800 m altitudine"><input type="checkbox" bind:checked={g.eave_snow} /> Zăpadă atârnată la streașină (peste ~800 m)</label>{/if}
            <label><span>Vânt din proiect (CR 1-1-4), zona pentru căprior</span>
              <select value={rs.roof.wind_all_zones ? "all" : (rs.roof.wind_zone ?? "")} onchange={(e) => setWind(e.currentTarget.value)}>
                <option value="all">toate pozițiile pe acoperiș, cea mai defavorabilă</option>
                <option value="">fără vânt</option>
                {#each ROOF_ZONES as z}<option value={z.id}>{z.label}</option>{/each}
              </select>
            </label>
          </div>
          {#if rs.roof.wind_all_zones}<Hint>Căpriorul se verifică în fiecare poziție de pe acoperiș (în patru ape și pe contur: zonele F … N din Tabel 4.5; zonele pe fâșii, după dimensiunile clădirii din „Date proiect”, la θ = 0° și 90°), cu presiune și cu suctiune, ca ipoteze care se exclud reciproc. Combinațiile CR 0 aleg cea mai defavorabilă, deci același căprior acoperă orice poziție pe acoperiș. Pane, popi și contrafișe primesc toate ipotezele.</Hint>{/if}
          {#if analysis?.rafter.seismic}{@const sd = analysis.rafter.seismic}<Hint>Seism (P100-1 simplificat): c = {fmtNum(sd.coefficient, 3)}, G + 0,4·S = {fmtNum(sd.weight, 3)} kN/m pe căprior → forță orizontală ±{fmtNum(sd.q, 3)} kN/m (AE+ / AE−), în gruparea seismică cu k<sub>mod</sub> instantaneu. Ajunge la pane, cosoroabe și ancore prin reacțiuni.</Hint>{/if}
          {#if rs.roof.panel}
            <PanelGirderForm bind:girder={rs.roof.panel.girder} {materials} inner />
            {#if rs.roof.panel.girder}<Hint>Căpriorul panoului = fața exterioară ({rs.roof.panel.per_face} piese) + fața interioară, legate prin traverse; interaxul = lățimea modulului. Cleștele dat e cel de pe o față și se pune pe ambele fețe.</Hint>
            {:else}<Hint>Panou cu cadru dublu: cele două fețe sunt identice și nu conlucrează, deci fiecare preia jumătate din fâșia modulului. Se calculează o față: căpriorul = {rs.roof.panel.per_face} piese alăturate, la jumătate din lățimea modulului; cleștele dat e cel de pe o față. Miezul (paie) nu se ia în calcul.</Hint>{/if}
          {/if}
          {#if rs.roof.auto_snow && !rs.roof.panel}
            <SnowDriftForm bind:drift={rs.roof.snow_drift} slope={g.slope_deg} detail={analysis?.rafter.snow_drift ?? null} ends={["streașină", "coamă"]} span="lungimea căpriorului pe proiecție" />
          {/if}
          <Hint>Greutatea proprie a căpriorilor, penelor și popilor se adaugă automat. Încărcările ajung la pane ca reacțiuni ale căpriorilor (componenta verticală), apoi la popi și contrafișe.</Hint>
        </fieldset>
        {#if !rs.roof.panel}
          <FireForm bind:fire={rs.roof.fire} exposureLabel="Fețe expuse la căpriori" note="Căpriorii (și cei de colț sau de dolie) se verifică pe fețele alese; panele, popii, contrafișele și cleștii pe toate cele patru fețe. Cosoroabele, tălpile și îmbinările nu se verifică la foc." />
        {/if}

        </DataSection>

        <DataSection id="roof-opt" n={4} title="Forme speciale și opțiuni">
          {#if !rs.roof.panel}
            <Fold title="Șarpantă generată pe conturul pereților" note={rs.roof.outline ? "activă" : ""} open={!!rs.roof.outline}>
          <fieldset>
            <legend>Șarpantă generată pe conturul pereților</legend>
            <label class="inline"><input type="checkbox" checked={!!rs.roof.outline} onchange={(e) => { rs.roof.outline = e.currentTarget.checked ? { points: preset("L"), hip: defaultHipMember() } : null; if (rs.roof.outline) { rs.roof.hip = null; rs.roof.valley = null; } }} /> Generează automat coamele, căpriorii de colț și doliile din conturul pereților</label>
            {#if rs.roof.outline}
              {@const o = rs.roof.outline}
              <div class="presets">
                <span class="muted small">Șabloane:</span>
                {#each [["rect", "dreptunghi"], ["L", "L"], ["T", "T"], ["U", "U"], ["Z", "Z"]] as [id, lbl]}<button class="ghost small" onclick={() => { o.points = preset(id); o.slopes = []; }}>{lbl}</button>{/each}
              </div>
              <table class="input posts-table">
                <thead><tr><th>Colț</th><th>x [m]</th><th>y [m]</th><th>Latura până la următorul [m]</th><th>Panta peretelui [°]</th><th></th></tr></thead>
                <tbody>
                  {#each o.points as p, i}
                    {@const q = o.points[(i + 1) % o.points.length]}
                    <tr>
                      <td>{i + 1}</td>
                      <td><input type="number" step="0.1" bind:value={p[0]} /></td>
                      <td><input type="number" step="0.1" bind:value={p[1]} /></td>
                      <td class="mono muted">{fmtNum(Math.hypot(q[0] - p[0], q[1] - p[1]))}</td>
                      <td class="slope-cell">
                        <input type="number" step="1" min="5" max="80" placeholder={String(rs.roof.geometry.slope_deg)} disabled={o.slopes?.[i] === 90}
                          value={o.slopes?.[i] != null && o.slopes[i] !== 90 ? o.slopes[i] : ""} onchange={(e) => setSlope(o, i, e.currentTarget.value === "" ? null : Number(e.currentTarget.value))} />
                        <label class="inline small"><input type="checkbox" checked={o.slopes?.[i] === 90} onchange={(e) => setSlope(o, i, e.currentTarget.checked ? 90 : null)} /> fronton</label>
                      </td>
                      <td><button class="link" onclick={() => { o.points.splice(i + 1, 0, [Math.round((p[0] + q[0]) / 2 * 100) / 100, Math.round((p[1] + q[1]) / 2 * 100) / 100]); if (o.slopes) o.slopes.splice(i + 1, 0, o.slopes[i] ?? null); }}>+ după</button>
                        <button class="link" onclick={() => { o.points.splice(i, 1); o.slopes?.splice(i, 1); }} disabled={o.points.length <= 3}>șterge</button></td>
                    </tr>
                  {/each}
                </tbody>
              </table>
              <Hint>Colțurile pereților (axele cosoroabelor), în ordine în jurul clădirii. Panta fiecărui perete (de la colțul lui la următorul) e implicit cea de la „Geometrie”; poți da alta (5°–80°) sau „fronton” (peretele urcă până sub acoperiș, apele vecine se termină pe el). Pana intermediară stă la aceeași cotă pe toate apele; streașina, interaxul, pana intermediară (inel la aceeași distanță de pereți), popii, încărcările și secțiunile se iau tot de aici. Deschiderea de la „Geometrie” nu mai contează: căpriorul se calculează pe apa cea mai adâncă.</Hint>
            {/if}
          </fieldset>
            </Fold>
            {#if !rs.roof.outline}
              <Fold title="Dolie (acoperiș în L sau T)" note={rs.roof.valley ? "activă" : ""} open={!!rs.roof.valley}>
          <fieldset>
            <legend>Dolie (acoperiș în L sau T)</legend>
            <label class="inline"><input type="checkbox" checked={!!rs.roof.valley} onchange={(e) => (rs.roof.valley = e.currentTarget.checked ? { wing_span: Math.round(g.span * 0.8 * 10) / 10, valleys: 1, valley: defaultHipMember() } : null)} /> O aripă cu aceeași pantă intră în acoperiș (dolie la 45° în plan)</label>
            {#if rs.roof.valley}
              <div class="grid">
                <label><span>Deschiderea aripii [m] (≤ {fmtNum(g.span)})</span><input type="number" step="0.1" min="1" max={g.span} bind:value={rs.roof.valley.wing_span} /></label>
                <label><span>Forma</span>
                  <select bind:value={rs.roof.valley.valleys}>
                    <option value={1}>în L (o dolie)</option>
                    <option value={2}>în T (două dolii)</option>
                  </select>
                </label>
              </div>
              <Hint>Aripa are aceeași pantă, deci dolia e la 45° în plan. Ciungii de dolie (de pe aripă și de pe apa principală) reazemă jos pe căpriorul de dolie și sus pe coame, iar căpriorul de dolie reazemă în colțul interior al pereților, în colțul penelor intermediare și la capătul coamei aripii. Aripa însăși (căpriorii ei întregi, penele) se calculează ca o șarpantă separată cu deschiderea ei.</Hint>
            {/if}
          </fieldset>
              </Fold>
              <Fold title="Acoperiș în patru ape" note={rs.roof.hip ? "activ" : ""} open={!!rs.roof.hip}>
          <fieldset>
            <legend>Acoperiș în patru ape</legend>
            <label class="inline"><input type="checkbox" checked={!!rs.roof.hip} onchange={(e) => (rs.roof.hip = e.currentTarget.checked ? { length: Math.round(g.span * 1.4 * 10) / 10, end_slope_deg: null, hip: defaultHipMember() } : null)} /> Fronturi înclinate (în 4 ape), cu căpriori de colț și ciungi</label>
            {#if rs.roof.hip}
              <div class="grid">
                <label><span>Lungimea clădirii (între pereții de fronton) [m]</span><input type="number" step="0.1" min="1" bind:value={rs.roof.hip.length} /></label>
                <label><span>Panta fronturilor [°] (gol = aceeași)</span><input type="number" step="1" min="5" max="75" value={rs.roof.hip.end_slope_deg ?? ""} onchange={(e) => (rs.roof.hip!.end_slope_deg = e.currentTarget.value === "" ? null : Number(e.currentTarget.value))} /></label>
              </div>
              {#if analysis?.hip}
                {@const h = analysis.hip}
                <Hint>Rezultă: coama de {fmtNum(h.ridge_length)} m{#if h.purlin_length_long !== null}, pana intermediară de {fmtNum(h.purlin_length_long)} m pe apa lungă și {fmtNum(h.purlin_length_end ?? 0)} m pe front{/if}. Popii și lungimea penelor de pe apele lungi se dau mai sus, la „Scaune (popi)”: pentru apele lungi pune lungimea penei egală cu cea de aici (pana de coamă e mai scurtă, deci e acoperitor). Pana de pe front se calculează singură, cu popi în colțuri și la cel mult distanța dintre scaune.</Hint>
              {/if}
              <Hint>Partea din mijloc se calculează ca șarpanta pe scaune. Frontul e o apă cu căpriorul din mijloc până la capătul coamei. Ciungii (căpriorii scurți) de pe ambele ape reazemă pe căpriorul de colț, care duce încărcările în colțul pereților, în colțul penelor și la capătul coamei (pop). Fără pană de coamă, capătul de sus al căpriorilor de colț trebuie oricum sprijinit (pop sau căpriorii întregi de la capăt).</Hint>
            {/if}
          </fieldset>
              </Fold>
            {/if}
          {/if}
          <Fold title="Tălpi sub popi" note={g.post_sills ? "da" : "nu"} open={g.post_sills}>
        <fieldset>
          <legend>Tălpi sub popi</legend>
          <label class="inline"><input type="checkbox" bind:checked={g.post_sills} /> Popii reazemă pe tălpi de lemn (se verifică strivirea tălpii sub pop, EC5 6.1.5)</label>
        </fieldset>
          </Fold>
        </DataSection>
      </DataLayout>
    {/if}
  </main>

  <ChecksPanel {groups} />
{/if}

<style>
  .roof-items tr.active td { background: #eef4fb; }
  .sub { font-size: 14px; margin: 14px 0 6px; }
  .presets { display: flex; gap: 6px; align-items: center; margin: 6px 0; }
  .reactions { display: flex; gap: 14px; flex-wrap: wrap; margin-bottom: 6px; }
</style>
