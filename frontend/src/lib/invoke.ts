// Apelul comenzilor Rust. O verificare imposibilă (mecanism, piesă fără tije) are utilizarea
// infinită, pe care JSON o trimite ca `null`; aici redevine infinit, altfel ar arăta „0%, trece”.
import { invoke as call } from "@tauri-apps/api/core";
import { begin } from "./ui/busy.svelte";

function restoreInfinity(x: unknown): void {
  if (Array.isArray(x)) {
    // listele de numere (rețele, câmpuri de tensiuni) nu au ce repara
    if (typeof x[0] === "number") return;
    for (const v of x) if (v !== null && typeof v === "object") restoreInfinity(v);
  } else if (x !== null && typeof x === "object") {
    const o = x as Record<string, unknown>;
    for (const k in o) {
      const v = o[k];
      if (v === null) {
        if (k.endsWith("utilization")) o[k] = Infinity;
      } else if (typeof v === "object") restoreInfinity(v);
    }
  }
}

// Numărul de ordine al cererilor, crescător: după el știe Rust ce calcule să oprească. Ultimul
// prag de oprire se ține minte și peste o reîncărcare a ferestrei, ca numerele noi să nu ajungă
// sub el (calculele ar fi oprite de la primul pas).
const STOP_KEY = "woodcalc-stop";
let ticket = Number(sessionStorage.getItem(STOP_KEY)) || 0;

/** Eroarea cu care se încheie un calcul oprit (aceeași ca în Rust, `ipc::STOPPED`). */
export const STOPPED = "Calculul a fost oprit.";
export const wasStopped = (e: unknown) => String(e) === STOPPED;

/**
 * Pentru `.catch(...)`: un calcul nereușit se înlocuiește cu `value`, dar nu și unul oprit, care
 * rămâne eroare. Altfel oprirea ar trece drept „nu ține” sau „nu există” și ar schimba rezultatul.
 */
export const orElse = <T>(value: T) => (e: unknown): T => {
  if (wasStopped(e)) throw e;
  return value;
};

/** Calculele unui proprietar (o pagină), cât sunt în lucru. */
export type Owned = Set<number>;
/** Trece calculele cerute de `call` pe numele unui proprietar (vezi `owned`). */
export type Own = <T>(call: () => T) => T;
let owner: Owned | null = null;

/**
 * Calculele cerute de `call` (până la primul lui `await`) se trec în `into` cât sunt în lucru,
 * ca proprietarul să le poată opri cu `stopCalculations(into)` când rezultatul nu mai interesează.
 */
export function owned<T>(into: Owned, call: () => T): T {
  const before = owner;
  owner = into;
  try {
    return call();
  } finally {
    owner = before;
  }
}

// Toate calculele trec prin comanda Rust `command` (woodcalc_core::ipc), cu numele și argumentele.
export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const mine = owner;
  const id = ++ticket;
  mine?.add(id);
  const done = begin();
  try {
    const r = await call<T>("command", { cmd, args: args ?? {}, ticket: id });
    restoreInfinity(r);
    return r;
  } finally {
    mine?.delete(id);
    done();
  }
}

/**
 * Oprește calculele: pe cele date sau, fără listă, pe toate cele cerute până acum (butonul
 * „Oprește”). Fiecare se încheie cu eroarea „Calculul a fost oprit.”
 */
export async function stopCalculations(tickets?: Owned): Promise<void> {
  let what: { before: number } | { tickets: number[] };
  if (tickets) {
    if (!tickets.size) return;
    what = { tickets: [...tickets] };
  } else {
    what = { before: ++ticket };
    sessionStorage.setItem(STOP_KEY, String(what.before));
  }
  // dacă cererea nu ajunge, calculele merg pur și simplu până la capăt
  await call("cancel", what).catch(() => {});
}
