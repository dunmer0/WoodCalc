// Numără gesturile utilizatorului (taste, clicuri, lipiri). După el se deosebește o schimbare a
// proiectului făcută de om de una făcută de aplicație singură (utilizarea scrisă după un calcul,
// structura 3D refăcută din șarpantă): doar prima e un pas de anulat și o modificare de salvat.
let count = 0;

if (typeof window !== "undefined") {
  for (const type of ["keydown", "pointerdown", "input", "change", "paste", "cut", "drop"]) {
    window.addEventListener(type, () => count++, { capture: true, passive: true });
  }
}

/** Câte gesturi a făcut utilizatorul până acum. */
export const inputCount = () => count;

/**
 * Proiectul ca text fără utilizările ținute minte lângă elemente (`lastUtil`): ele se rescriu
 * după fiecare calcul și nu sunt o modificare a proiectului.
 */
export const withoutResults = (json: string) => json.replace(/"lastUtil":(?:null|[-+0-9.eE]+),?/g, "");
