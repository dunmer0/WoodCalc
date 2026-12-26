// Anulare / refacere pentru tot proiectul (Ctrl+Z, Ctrl+Y). Fiecare pas ține proiectul de
// dinaintea lui, ca text; imaginile breviarului nu intră (sunt mari și au ștergerea lor).
//
// Un pas = modificările făcute de utilizator fără pauză (tastarea unui număr, o tragere cu
// mouse-ul). Ce schimbă aplicația singură după aceea (utilizarea după calcul, structura 3D
// legată de șarpantă) se lipește de starea de acum și nu devine pas separat.
//
// Modelul 3D are anularea lui, mai fină (ține și selecția); pașii făcuți acolo apar și aici,
// ca istoria să rămână una singură, în ordinea în care s-a lucrat.
import { tick } from "svelte";
import { store, type Project, type ViewKind } from "../project.svelte";
import { inputCount, withoutResults } from "./input";

type View = { kind: ViewKind; index: number };
/** `state` = proiectul de pus la loc, `view` = elementul pe care s-a lucrat la pasul respectiv. */
interface Step { state: string; view: View }

/** Câți pași se țin și cât ocupă cel mult împreună [caractere]. */
const MAX_STEPS = 200;
const MAX_CHARS = 60e6;
/** Modificările la mai puțin de atât una de alta fac un singur pas [ms]. */
const GROUP_MS = 500;

let past: Step[] = [];
let future: Step[] = [];
/** Proiectul de acum, cum l-a văzut ultima dată istoria. */
let present: string | null = null;
let presentKey = "";
/** Pasul în curs (utilizatorul încă tastează / trage). */
let group: Step | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
/** Starea tocmai pusă la loc de anulare: nu e o modificare nouă. */
let applying = false;
let seenInput = 0;
/** Câte schimbări a făcut utilizatorul (vezi `historyKey`). */
let changes = 0;

/** Pentru butoane: câți pași se pot anula și reface. */
export const history = $state({ undo: 0, redo: 0 });

function publish() {
  history.undo = past.length + (group ? 1 : 0);
  history.redo = future.length;
}

function commit() {
  clearTimeout(timer);
  if (!group) return;
  const step = group;
  group = null;
  // dus-întors în același pas (tastat și șters la loc): nu e nimic de anulat
  if (withoutResults(step.state) === presentKey) return publish();
  past.push(step);
  let chars = past.reduce((n, s) => n + s.state.length, 0);
  while (past.length > MAX_STEPS || (chars > MAX_CHARS && past.length > 1)) chars -= past.shift()!.state.length;
  publish();
}

/** De chemat la fiecare schimbare a proiectului, cu proiectul ca text (fără imaginile breviarului). */
export function recordChange(body: string) {
  if (present === null || applying) {
    present = body;
    presentKey = withoutResults(body);
    return;
  }
  if (body === present) return;
  const key = withoutResults(body);
  const byUser = inputCount() !== seenInput && key !== presentKey;
  seenInput = inputCount();
  if (byUser) {
    group ??= { state: present, view: { ...store.view } };
    future = [];
    changes++;
    clearTimeout(timer);
    timer = setTimeout(commit, GROUP_MS);
  }
  present = body;
  presentKey = key;
  publish();
}

/** Alt proiect (nou, deschis, recuperat): istoria începe de la zero. */
export function resetHistory() {
  clearTimeout(timer);
  past = [];
  future = [];
  group = null;
  present = null;
  publish();
}

const LISTS: Record<Exclude<ViewKind, "building">, keyof Project> = {
  element: "elements", roof: "roofs", truss: "trusses", joint: "joints", wall: "walls", floor: "floors", structure: "structures",
};

const exists = (p: Project, v: View) => v.kind === "building" || v.index < ((p[LISTS[v.kind]] as unknown[] | undefined)?.length ?? 0);

/** Elementul de arătat după o anulare: cel al pasului; dacă nu mai există, cel de acum sau primul din proiect. */
function validView(p: Project, v: View): View {
  if (exists(p, v)) return v;
  if (exists(p, store.view)) return { ...store.view };
  const kind = (Object.keys(LISTS) as (keyof typeof LISTS)[]).find((k) => exists(p, { kind: k, index: 0 }));
  return { kind: kind ?? "element", index: 0 };
}

function apply(step: Step) {
  const images = $state.snapshot(store.project.report?.images);
  const p = JSON.parse(step.state) as Project;
  if (images && p.report) p.report.images = images;
  present = step.state;
  presentKey = withoutResults(step.state);
  applying = true;
  store.project = p;
  store.view = validView(p, step.view);
  void tick().then(() => (applying = false));
  publish();
}

export function undo() {
  commit();
  const step = past.pop();
  if (!step || present === null) return;
  future.push({ state: present, view: step.view });
  apply(step);
}

export function redo() {
  commit();
  const step = future.pop();
  if (!step || present === null) return;
  past.push({ state: present, view: step.view });
  apply(step);
}

// Într-un câmp de text, Ctrl+Z e întâi al câmpului (anulează ce s-a tastat în el). Dacă însă
// proiectul s-a schimbat de când câmpul are focusul, tastarea a ajuns deja în proiect și
// anularea proiectului e cea așteptată.
let changesAtFocus = 0;
if (typeof window !== "undefined") window.addEventListener("focusin", () => (changesAtFocus = changes), true);

const isTextField = (t: EventTarget | null) =>
  t instanceof HTMLTextAreaElement || (t instanceof HTMLInputElement && !["checkbox", "radio", "range", "button", "file", "color"].includes(t.type)) || (t instanceof HTMLElement && t.isContentEditable);

/**
 * Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z. Întoarce `true` dacă a tratat tasta.
 * În Modelul 3D (pagina structurii) tastele sunt ale lui, iar cu o fereastră deschisă peste
 * aplicație (Date proiect, Setări, breviar) rămân ale câmpurilor ei.
 */
export function historyKey(e: KeyboardEvent): boolean {
  if (!(e.ctrlKey || e.metaKey) || e.altKey) return false;
  const k = e.key.toLowerCase();
  if (k !== "z" && k !== "y") return false;
  if (store.view.kind === "structure" || store.reportOpen || store.exportOpen || document.querySelector("dialog[open]")) return false;
  if (isTextField(e.target) && changes === changesAtFocus) return false;
  e.preventDefault();
  if (k === "y" || e.shiftKey) redo();
  else undo();
  return true;
}
