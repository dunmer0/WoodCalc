// Ce faci cu unealta aleasă: rândul de explicații al vederii 3D.
import type { Tool } from "../structure/Frame3D.svelte";

const CHAIN = "Click = primul punct, apoi click pe fiecare punct următor (bara se continuă din ultimul). Shift = pe axa X / Y / Z, o cifră = lungimea exactă (Enter). Click dreapta sau Esc = termină lanțul.";
const TEXT: Partial<Record<Tool, string>> = {
  bar: CHAIN,
  beam: "Grinzi pe nivelul ales: click pe capetele stâlpilor sau pe grilă. Grinda se împarte singură unde trece peste un stâlp și rămâne continuă acolo; articulațiile se pun doar în punctele apăsate. " + CHAIN,
  wall: "Click pe capătul peretelui, apoi pe fiecare colț următor (Shift = pe axa X / Y, o cifră = lungimea exactă, Enter). Se prinde de grilă, de noduri și de ceilalți pereți. Click dreapta sau Esc = termină. Golurile se pun în dreapta, cu peretele selectat.",
  deck: "Click pe două colțuri opuse ale panoului, pe axele pereților sau ale grinzilor de sub el. Deschiderea se pune pe latura scurtă; se schimbă în dreapta.",
  post: "Click pe grilă sau pe un punct = stâlp vertical de la bază la vârf. Trage un dreptunghi = stâlpi pe toate intersecțiile grilei din el. Cel mai ușor în vederea de sus; rotița = zoom, click dreapta + trage = deplasare.",
  brace: "Click pe nodul de sus al unui stâlp: se pun contrafișe spre fiecare grindă din nod, la distanța aleasă pe stâlp și pe grindă.",
  node: "Click = nod nou în punctul prins (pe o bară, o împarte).",
  surface: "Click pe nodurile conturului, în ordine; click pe primul nod sau Enter închide suprafața. Esc = renunță.",
  load: "Click pe un nod = forță în nod, click pe o bară = încărcare distribuită, pe acțiunea aleasă; valorile se editează în dreapta.",
  roof: "Click pe colțurile conturului acoperișului, în ordine (pe axa pereților, la cota lor); click pe primul colț sau Enter îl închide. Panta, interaxul și panele se aleg sus.",
  opening: "Click pe o suprafață, în două colțuri opuse ale golului (fereastră, coș). Marginile se prind de fețele căpriorilor. Barele din dreptul golului se întrerup și se pun singure jugurile. Esc = renunță.",
  measure: "Click pe două puncte: distanța și Δx, Δy, Δz apar lângă ele. Cu „păstrează cota” bifat, cota rămâne în model.",
  extend: "Click pe bara până la care se prelungește, apoi pe fiecare bară de prelungit (lângă capătul ei). Esc = gata.",
  trim: "Click pe bara la care se taie, apoi pe partea de tăiat din fiecare bară care o încrucișează. Esc = gata.",
  fill: "Click pe prima bară, apoi pe a doua: între ele se pun bare la interaxul ales (măsurat pe prima bară).",
  box: "Trage un dreptunghi: se selectează nodurile din el și barele cu ambele capete în el (Shift = adaugă).",
  rotate: "Click pe centrul rotirii, apoi pe un punct de referință și pe ținta lui (Shift = pas de 15°). După centru poți tasta unghiul (Enter). Rotirea e în jurul axei perpendiculare pe planul de lucru.",
  mirror: "Click pe două puncte ale axei de oglindire, în planul de lucru (oglinda e perpendiculară pe plan).",
};
const MOVE = "Click pe punctul de bază, apoi pe destinație (Shift = pe axa X / Y / Z, o cifră = distanța exactă pe direcția cursorului, Enter).";
const VERB: Partial<Record<Tool, string>> = { move: "muți", copy: "copiezi", rotate: "rotești", mirror: "oglindești" };

/** `picked` = câte noduri a prins „Întinde” */
export function toolHint(tool: Tool, selected: boolean, picked: number): string {
  const verb = VERB[tool];
  if (verb) return `${selected ? TEXT[tool] ?? MOVE : `Selectează întâi ce vrei să ${verb} (click, Shift + click), apoi dă punctele.`} Esc = renunță.`;
  if (tool === "stretch") {
    return picked ? `${picked} noduri prinse: click pe punctul de bază, apoi pe destinație (Shift = pe axă, o cifră = distanța exactă). Esc = renunță.` : "Trage un dreptunghi peste nodurile care se mută (de ex. o latură a garajului); barele care ies din el se lungesc.";
  }
  return TEXT[tool] ?? "Trage = rotire, click dreapta + trage = deplasare, rotița = zoom. Click = selectează, Shift + click = adaugă la selecție. Trage de un nod = îl muți (barele legate vin după el). Click dreapta = meniu. Axe: roșu X, verde Y, albastru Z.";
}
