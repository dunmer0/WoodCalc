// Preferințe de afișare (nu țin de proiect): se păstrează pe calculator.
const KEY = "woodcalc-ui";

export const PANE_DEFAULTS = { sideW: 270, checksW: 340, tableH: 260 };

type Ui = {
  hints: boolean; sideW: number; checksW: number;
  /** Plăcile și tijele îmbinărilor în desenul structurii 3D */
  joints3d: boolean;
  /** Tabelul de sub modelul 3D și înălțimea lui */
  tableOpen: boolean; tableH: number;
  /** Secțiunile panoului de proprietăți, deschise sau strânse de utilizator */
  sections: Record<string, boolean>;
};

function load(): Ui {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "{}");
    const num = (x: unknown, d: number) => (typeof x === "number" && Number.isFinite(x) ? x : d);
    return { hints: !!v.hints, sideW: num(v.sideW, PANE_DEFAULTS.sideW), checksW: num(v.checksW, PANE_DEFAULTS.checksW), joints3d: v.joints3d !== false, tableOpen: v.tableOpen === true, sections: v.sections && typeof v.sections === "object" ? v.sections : {}, tableH: num(v.tableH, PANE_DEFAULTS.tableH) };
  } catch {
    return { hints: false, ...PANE_DEFAULTS, joints3d: true, tableOpen: false, sections: {} };
  }
}

export const ui = $state(load());

/** Starea ferestrei, nesalvată: modelarea 3D pe toată fereastra și lista de elemente deschisă peste ea */
export const layout = $state({ modeling: false, tree: false });

export function saveUi() {
  try {
    localStorage.setItem(KEY, JSON.stringify(ui));
  } catch {
    /* fără spațiu */
  }
}
