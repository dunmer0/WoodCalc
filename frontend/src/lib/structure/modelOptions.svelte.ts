// Opțiunile uneltelor din fila Model 3D, adunate într-un singur obiect: ce alege omul în bara
// de opțiuni a unei unelte, în bara de stare (plan de lucru, pas, prinderi) și în formularele
// mici din panoul de proprietăți. Trăiesc cât pagina structurii, deci rămân la schimbarea filei.
// Valorile cu „Set” sunt alegeri făcute de om; cât sunt null, pagina propune ea o valoare.
import { defaultRoofTool } from "./roofTool";
import type { Snaps, WorkPlane } from "./frame3d/types";
import type { SBar, SWall } from "./structure3d";

export class ModelOptions {
  // planul de lucru și prinderile
  planeKind = $state<WorkPlane["kind"]>("z");
  planeValue = $state(0);
  snapStep = $state(0.1);
  snaps = $state<Snaps>({ perp: true, par: true, ext: true, bg: true });
  /** Lungimea tastată în timpul desenării */
  lenText = $state("");

  // stâlp, grindă, contrafișe
  postBaseSet = $state<number | null>(null);
  postTopSet = $state<number | null>(null);
  postSectionSet = $state<number | null>(null);
  postSupport = $state<"pinned" | "fixed" | "free">("pinned");
  postHingeTop = $state(true);
  beamSectionSet = $state<number | null>(null);
  beamHinged = $state(true);
  braceSectionSet = $state<number | null>(null);
  braceLen = $state(0.6);

  // bară liberă
  drawSection = $state(0);
  drawHinged = $state(false);
  /** „Desenează la fel ca bara asta” */
  drawLike = $state<SBar | null>(null);
  drawLikeName = $state("");

  // pereți și planșee
  wallKind = $state<SWall["kind"]>("paeco");
  deckKind = $state<"panel" | "joists" | "roof">("panel");
  deckZSet = $state<number | null>(null);

  // încărcări
  loadActionPick = $state(0);
  shownLoads = $state<number | null>(null);

  // mută, copiază, rotește, oglindește
  tf = $state({ op: "move" as "move" | "copy" | "mirror" | "rotate", dx: 0, dy: 0, dz: 0, count: 1, link: false, linkSection: 1, axis: "x" as "x" | "y" | "z", at: 0, angle: 90, cx: 0, cy: 0, mirrorCopy: true, rotCopy: false, group: false });

  // măsurare, umplere, acoperiș pe contur
  keepDim = $state(false);
  fillSpacing = $state(0.6);
  fillEnds = $state(false);
  fillHinged = $state(true);
  fillSectionSet = $state<number | null>(null);
  roofOpt = $state(defaultRoofTool());

  // gol în suprafață
  holeFrame = $state(true);
  holeGlazed = $state(true);
  holeSides = $state(true);
  holeDouble = $state(false);
  holeSection = $state<number | null>(null);

  // formularele din panoul de proprietăți
  newNode = $state({ x: 0, y: 0, z: 0 });
  newSection = $state(0);
  newHinges = $state(true);
  splitAt = $state(0.5);
  viewName = $state("");
}
