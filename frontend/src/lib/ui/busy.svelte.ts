// Calculele aflate în lucru. Când durează, fereastra arată „Se calculează…” cu butonul „Oprește”.

/** După cât timp apare indicatorul: calculele obișnuite se termină înainte. */
const SHOW_AFTER = 1500;
/** Pauza dintre două calcule înlănțuite (de exemplu la breviar) care nu ascunde indicatorul. */
const GAP = 200;

export const busy = $state({ shown: false, since: 0 });

let running = 0;
let since = 0;
let show: ReturnType<typeof setTimeout> | undefined;
let hide: ReturnType<typeof setTimeout> | undefined;

/** Începe un calcul; funcția întoarsă îl încheie. */
export function begin(): () => void {
  // Aici se ating doar variabile simple: un calcul poate fi cerut și din desenarea unei pagini,
  // unde starea urmărită de Svelte nu are voie să se schimbe.
  clearTimeout(hide);
  if (running++ === 0 && since === 0) {
    since = Date.now();
    show = setTimeout(() => {
      busy.since = since;
      busy.shown = true;
    }, SHOW_AFTER);
  }
  return () => {
    if (--running > 0) return;
    hide = setTimeout(() => {
      clearTimeout(show);
      since = 0;
      busy.shown = false;
    }, GAP);
  };
}
