<script module lang="ts">
  // Mersul creării îmbinărilor ține de structură, nu de filă: „Rezultate” și „Model 3D” arată același lucru
  class Run { progress = $state(""); message = $state(""); stop = $state(false); }
  const runs = new Map<string, Run>();
  export function runOf(id: string): Run {
    let r = runs.get(id);
    if (!r) runs.set(id, (r = new Run()));
    return r;
  }
</script>

<script lang="ts">
  // Îmbinările unei structuri 3D: le creează pe toate dintr-un click, câte una pentru fiecare fel
  // de nod, și ține tabelul lor (nodurile acoperite, alcătuirea, utilizarea).
  import { select, store, type JointState } from "../project.svelte";
  import type { StructureState } from "./structure3d";
  import { JointPlanner, letRaftersSlip, jointsOf, nodeList, PLATE_OPTIONS, SEAT, structureStamp, TIMBER_OPTIONS } from "./structureJoints";
  import { raiseRafters, seatText } from "../joints/seat";
  import { passes } from "../nodes/plateSetup";
  import { pct, utilClass } from "../types";

  let { st }: { st: StructureState } = $props();
  const p = $derived(store.project);
  const mine = $derived(jointsOf(p, st.id));
  const covers = $derived(mine.filter((j) => j.from3d!.cover && (j.node || j.seat)));
  const stale = $derived.by(() => {
    if (!covers.length) return false;
    const now = structureStamp($state.snapshot(st) as StructureState, $state.snapshot(p) as typeof p);
    return covers.some((j) => j.from3d!.cover!.stamp !== now);
  });
  const run = $derived(runOf(st.id));

  const plain = <T,>(x: T) => $state.snapshot(x) as T;
  const planner = () => new JointPlanner(plain(st), plain(p));
  const live = (id: string) => store.project.joints.find((j) => j.id === id);

  /** Creează îmbinările lipsă și le recalculează pe cele existente la eforturile de acum */
  export async function all() {
    // calculul merge mai departe și dacă se schimbă fila, deci ține structura și lista de la început
    const own = st, before = covers, id = own.id, job = runOf(id);
    const planner = () => new JointPlanner(plain(own), plain(store.project));
    if (job.progress) return;
    job.message = "";
    job.stop = false;
    job.progress = "Caut nodurile identice…";
    try {
      const slip = await letRaftersSlip(own.spec, planner, plain(store.project).joints);
      let pl = planner();
      const seats = await pl.seats();
      // căpriorii se desenează pe pană, nu prin ea; axele de calcul nu se mută
      const raised = raiseRafters(own.spec, seats);
      if (raised) pl = planner();
      const groups = await pl.groups();
      const kept = new Set<string>();
      let made = 0, redone = 0;
      const next = () => Math.max(0, ...store.project.joints.map((j) => Number(/^J(\d+) ·/.exec(j.name)?.[1] ?? 0))) + 1;
      const deleted = () => !(store.project.structures ?? []).some((x) => x.id === id);
      for (let k = 0; k < groups.length && !job.stop; k++) {
        const g = groups[k];
        const loads = pl.open(g);
        if (!loads.length) continue;
        job.progress = `Îmbinarea ${k + 1} din ${groups.length}: ${g.joint.input.spec.members.map((m) => m.name).join(" + ")}`;
        const old = before.find((j) => j.from3d!.cover!.key === g.key && !kept.has(j.id));
        if (old) {
          kept.add(old.id);
          const c = plain(old);
          const utilization = await pl.recheck(k, loads, c);
          await pl.write(k, loads, c, { utilization, option: c.from3d!.cover!.option, auto: c.from3d!.cover!.auto });
          const j = live(old.id);
          if (j) Object.assign(j, { node: c.node, from3d: c.from3d, lastUtil: c.lastUtil });
          redone++;
          continue;
        }
        const r = await pl.auto(k, loads);
        // structura a fost ștearsă sau s-a deschis alt proiect în timpul calculului
        if (deleted()) return;
        const j = await pl.create(k, next());
        await pl.write(k, loads, j, { ...r, auto: true });
        store.project.joints.push(j);
        kept.add(j.id);
        made++;
      }
      for (let k = 0; k < seats.length && !job.stop; k++) {
        const g = seats[k];
        const loads = pl.openSeats(g);
        if (!loads.length) continue;
        job.progress = `Căpriorii pe pane, ${k + 1} din ${seats.length}: ${g.names.join(" pe ")}`;
        const old = before.find((j) => j.seat && j.from3d!.cover!.key === g.key && !kept.has(j.id));
        const j = old ? plain(old) : pl.createSeat(g, next());
        await pl.writeSeat(g, loads, j, false);
        if (deleted()) return;
        kept.add(j.id);
        if (old) {
          const t = live(old.id);
          if (t) Object.assign(t, { seat: j.seat, from3d: j.from3d, lastUtil: j.lastUtil });
          redone++;
        } else {
          store.project.joints.push(j);
          made++;
        }
      }
      const gone = job.stop ? [] : before.filter((j) => !kept.has(j.id));
      job.message = [
        made ? `${made === 1 ? "O îmbinare nouă" : `${made} îmbinări noi`}.` : "",
        redone ? `${redone === 1 ? "O îmbinare recalculată" : `${redone} îmbinări recalculate`} la eforturile de acum, cu tijele păstrate.` : "",
        slip ? `${slip} căpriori stau pe pană în șuruburi care lunecă puțin sub împingere, iar coama o duc popa și grinda transversală. Lunecarea e pusă în model, la capătul de jos al căpriorilor, deci verifică din nou utilizarea structurii.` : "",
        raised ? `${raised} căpriori s-au ridicat în desen la locul lor, pe pane; axele de calcul au rămas în noduri.` : "",
        gone.length ? `Nu mai au noduri în structură: ${gone.map((j) => j.name).join("; ")}.` : "",
        job.stop ? "Oprit înainte de final." : "",
        !made && !redone && !job.stop ? "Structura nu are noduri de îmbinat." : "",
      ].filter(Boolean).join(" ");
    } catch (e) {
      job.message = String(e);
    } finally {
      job.progress = "";
    }
  }

  /** Altă alcătuire pentru o îmbinare din tabel */
  async function change(j: JointState, option: string) {
    const job = runOf(st.id);
    if (job.progress) return;
    job.message = "";
    job.progress = `Dimensionez ${j.name}…`;
    try {
      const pl = planner();
      if (option === SEAT) {
        const g = (await pl.seats()).find((x) => x.key === j.from3d!.cover!.key);
        if (!g) throw new Error("Reazemele îmbinării s-au schimbat în structură. Apasă „Actualizează îmbinările”.");
        const c = plain(j);
        await pl.writeSeat(g, pl.openSeats(g), c, true);
        const t = live(j.id);
        if (t) Object.assign(t, { seat: c.seat, from3d: c.from3d, lastUtil: c.lastUtil });
        return;
      }
      const k = (await pl.groups()).findIndex((g) => g.key === j.from3d!.cover!.key);
      if (k < 0) throw new Error("Nodurile îmbinării s-au schimbat în structură. Apasă „Actualizează îmbinările”.");
      const loads = pl.open((await pl.groups())[k]);
      const r = option === "auto" ? await pl.auto(k, loads) : await pl.size(k, loads, option);
      const c = plain(j);
      await pl.write(k, loads, c, { ...r, auto: option === "auto" });
      const t = live(j.id);
      if (t) Object.assign(t, { node: c.node, from3d: c.from3d, lastUtil: c.lastUtil });
    } catch (e) {
      job.message = e instanceof Error ? e.message : String(e);
    } finally {
      job.progress = "";
    }
  }

  function removeAll() {
    const ids = new Set(covers.map((j) => j.id));
    store.project.joints = store.project.joints.filter((j) => !ids.has(j.id));
    run.message = "";
  }
  const open = (j: JointState) => select("joint", store.project.joints.findIndex((x) => x.id === j.id));
  const failing = $derived(covers.filter((j) => !passes(j.lastUtil ?? 0)).length);
</script>

<section class="panel sj" id="structure-joints">
  <h3>Îmbinările structurii</h3>
  {#if !covers.length && !run.progress}
    <p class="muted small">Programul găsește nodurile identice și face câte o îmbinare pentru fiecare fel de nod, dimensionată la eforturile tuturor nodurilor ei.</p>
  {/if}
  <div class="acts">
    <button class="small primary" disabled={!!run.progress} onclick={all}>{covers.length ? "Actualizează îmbinările" : "Creează toate îmbinările"}</button>
    {#if run.progress}<span class="small" role="status">{run.progress}</span><button class="small outline" disabled={run.stop} onclick={() => (run.stop = true)}>Oprește</button>
    {:else if stale}<span class="small warn-text">Structura sau încărcările s-au schimbat de la ultimul calcul al îmbinărilor.</span>{/if}
  </div>
  {#if run.message}<p class="small" role="status">{run.message}</p>{/if}
  {#if covers.length}
    <table class="small">
      <thead><tr><th>Îmbinarea</th><th>Noduri</th><th>Alcătuirea</th><th>Utilizare</th></tr></thead>
      <tbody>
        {#each covers as j (j.id)}
          {@const c = j.from3d!.cover!}
          {@const n = new Set(c.places.map((x) => x.node)).size}
          <tr>
            <td><button class="link" onclick={() => open(j)}>{j.name}</button></td>
            <td><strong>{n}</strong> <span class="muted">({nodeList(c.places, 4)})</span></td>
            <td>
              {#if j.seat}
                Așezat pe pană: {seatText(j.seat.spec)}
                <button class="link" disabled={!!run.progress} title="Alege din nou șurubul, crestătura și poziția pentru eforturile de acum" onclick={() => change(j, SEAT)}>Redimensionează</button>
              {:else}
              <select aria-label={`Alcătuirea pentru ${j.name}`} disabled={!!run.progress} value={c.option} onchange={(e) => change(j, e.currentTarget.value)}>
                <option value="auto">Alege programul</option>
                <optgroup label="Plăcuțe metalice">{#each PLATE_OPTIONS as o}<option value={o.id}>{o.label}</option>{/each}</optgroup>
                <optgroup label="Fără plăcuțe">{#each TIMBER_OPTIONS as o}<option value={o.id}>{o.label}</option>{/each}</optgroup>
              </select>
              {/if}
            </td>
            <td class="mono {utilClass(j.lastUtil ?? 0)}">{j.lastUtil === null ? "—" : pct(j.lastUtil)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="small">
      {#if failing}<span class="bad">{failing === 1 ? "O îmbinare nu trece" : `${failing} îmbinări nu trec`}: alege altă alcătuire sau deschide-o.</span>{:else}<span class="ok">Toate îmbinările trec.</span>{/if}
      <button class="link" disabled={!!run.progress} onclick={removeAll}>Șterge îmbinările create aici</button>
    </p>
  {/if}
  {#if mine.length > covers.length}<p class="muted small">Îmbinările făcute de tine separat rămân ale tale: {mine.filter((j) => !j.from3d!.cover).map((j) => j.name).join("; ")}.</p>{/if}
</section>

<style>
  .sj { display: flex; flex-direction: column; gap: 8px; }
  .sj h3, .sj p { margin: 0; }
  .acts { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
  .acts button { margin: 0; }
  .warn-text { color: var(--warn, #9a6700); }
  select { max-width: 260px; }
</style>
