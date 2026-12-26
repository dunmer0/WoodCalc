// Recalculul automat al unei pagini de element, același pentru toate paginile.
import { untrack } from "svelte";
import { store } from "../project.svelte";

export interface AutoRecalc {
  /** Calculează acum, fără întârziere, chiar dacă datele nu s-au schimbat. */
  now(): void;
}

/**
 * Pornește calculul ori de câte ori se schimbă datele paginii.
 *
 * - `key()` adună ca text tot ce intră în calcul; `null` înseamnă că nu e nimic de calculat.
 *   Când textul se schimbă, după `delay` ms fără alte modificări se cheamă `run`.
 * - `run(stale)` face calculul. După fiecare `await` întreabă `stale()` și renunță dacă între
 *   timp a pornit un calcul mai nou, ca un răspuns întârziat să nu îl acopere pe cel nou.
 * - `reset()` golește rezultatele când se alege alt element de același fel. Calculul pornește
 *   apoi din nou, chiar dacă noul element are exact aceleași date ca cel dinainte.
 */
export function autoRecalc(opts: {
  key: () => string | null;
  run: (stale: () => boolean) => Promise<void>;
  reset?: () => void;
  delay?: number;
}): AutoRecalc {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let lastKey = "";
  let seq = 0;
  const start = (key: string) => {
    lastKey = key;
    const my = ++seq;
    void opts.run(() => my !== seq);
  };
  const reset = opts.reset;
  if (reset) {
    // înaintea efectului de mai jos: după golire, cheia nu mai e „aceeași” și calculul repornește
    $effect(() => {
      store.view.kind;
      store.view.index;
      untrack(reset);
      lastKey = "";
    });
  }
  $effect(() => {
    const key = opts.key();
    if (key === null || key === lastKey) return;
    clearTimeout(timer);
    timer = setTimeout(() => start(key), opts.delay ?? 250);
  });
  return {
    now() {
      const key = untrack(opts.key);
      if (key === null) return;
      clearTimeout(timer);
      start(key);
    },
  };
}
