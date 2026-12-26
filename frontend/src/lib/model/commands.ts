// Comenzile din Model 3D: numele, tasta, explicația și pictograma, plus grupurile din bara din stânga.
// O comandă nouă = un rând în COMMANDS, id-ul ei într-un grup din GROUPS (sau în RAIL_TOP / RAIL_END)
// și, dacă nu e unealtă de desen, acțiunea ei în `actions` din StructureView.
import type { Tool } from "../structure/frame3d/types";
import type { IconName } from "./icons";

export type Command = {
  id: string;
  label: string;
  /** Tasta (litera singură) sau scurtătura scrisă în explicație */
  key?: string;
  hint: string;
  icon: IconName;
  /** Unealta din vederea 3D; fără ea, comanda e o acțiune */
  tool?: Tool;
  /** Cuvinte după care se mai găsește în căutare */
  also?: string;
};

export const COMMANDS: Command[] = [
  { id: "select", label: "Selectează", key: "S", hint: "Click pe o bară, un nod sau o suprafață; Shift adaugă la selecție", icon: "select", tool: "select" },
  { id: "box", label: "Dreptunghi", key: "R", hint: "Selectează tot ce prinzi într-un dreptunghi", icon: "box", tool: "box" },
  { id: "filter", label: "După proprietăți", hint: "Alege barele după secțiune, direcție, lungime sau utilizare", icon: "filter", also: "selectează după" },
  { id: "post", label: "Stâlp", key: "P", hint: "Click sau dreptunghi pe grilă, de la nivelul de jos la cel de sus", icon: "post", tool: "post" },
  { id: "beam", label: "Grindă", key: "G", hint: "Click pe capetele stâlpilor; se împarte singură la intersecții", icon: "beam", tool: "beam" },
  { id: "brace", label: "Contrafișe", key: "C", hint: "Click pe capul stâlpului: câte o contrafișă la 45° spre fiecare grindă", icon: "brace", tool: "brace" },
  { id: "bar", label: "Bară", key: "B", hint: "Bară oarecare între două puncte, cu lungime tastată", icon: "bar", tool: "bar" },
  { id: "fill", label: "Umple", key: "U", hint: "Bare la interax între două bare alese (căpriori, grinzi de planșeu)", icon: "fill", tool: "fill", also: "căpriori interax" },
  { id: "node", label: "Nod", key: "N", hint: "Punct nou pe grilă sau la coordonate", icon: "node", tool: "node" },
  { id: "roof", label: "Acoperiș", key: "A", hint: "Șarpantă pe un contur: căpriori, coame, pane", icon: "roof", tool: "roof", also: "șarpantă căpriori" },
  { id: "wall", label: "Perete", key: "V", hint: "Perete PAECO, timberframe sau de compartimentare", icon: "wall", tool: "wall", also: "paeco timberframe" },
  { id: "deck", label: "Panou", key: "J", hint: "Planșeu sau acoperiș din panouri PAECO", icon: "deck", tool: "deck", also: "planșeu paeco" },
  { id: "hole", label: "Gol", key: "X", hint: "Fereastră de mansardă sau coș: taie barele și pune juguri", icon: "hole", tool: "opening", also: "fereastră mansardă coș jug bordaj" },
  { id: "surface", label: "Suprafață", key: "F", hint: "Conturul pe care se așază încărcările", icon: "surface", tool: "surface" },
  { id: "load", label: "Încărcare", key: "L", hint: "Forță pe nod sau încărcare pe bară", icon: "load", tool: "load" },
  { id: "climate", label: "Vânt, zăpadă, seism", hint: "Zonele de vânt, zăpada aglomerată, seismul și ordinul 2", icon: "climate", also: "wind ordinul 2" },
  { id: "move", label: "Mută", key: "M", hint: "Punct de bază, apoi destinație", icon: "move", tool: "move" },
  { id: "copy", label: "Copiază", key: "D", hint: "Una sau mai multe copii, opțional ca grup repetat", icon: "copy", tool: "copy" },
  { id: "rotate", label: "Rotește", key: "T", hint: "Centru, referință, țintă", icon: "rotate", tool: "rotate" },
  { id: "mirror", label: "Oglindește", key: "O", hint: "Față de o axă dată din două puncte", icon: "mirror", tool: "mirror" },
  { id: "stretch", label: "Întinde", key: "W", hint: "Dreptunghi peste nodurile de mutat; barele legate se lungesc", icon: "stretch", tool: "stretch" },
  { id: "extend", label: "Prelungește", key: "E", hint: "Prelungește barele până la o bară", icon: "extend", tool: "extend" },
  { id: "trim", label: "Taie", key: "K", hint: "Taie barele la o bară", icon: "trim", tool: "trim" },
  { id: "split", label: "Împarte", hint: "Împarte bara la o cotă și pune nod", icon: "split" },
  { id: "align", label: "Aliniază", hint: "Așază bara deasupra, sub sau lângă bara vecină", icon: "align" },
  { id: "connect", label: "Leagă barele", hint: "Pune noduri la toate intersecțiile nelegate", icon: "connect" },
  { id: "measure", label: "Măsoară", key: "Q", hint: "Distanța dintre două puncte; poate lăsa o cotă în model", icon: "measure", tool: "measure", also: "cotă distanță" },
  { id: "hide", label: "Ascunde", key: "H", hint: "Ascunde selecția", icon: "hide" },
  { id: "isolate", label: "Izolează", key: "I", hint: "Arată doar selecția", icon: "isolate" },
  { id: "plane", label: "Doar planul", hint: "Arată doar cadrul sau nivelul de lucru", icon: "plane" },
  { id: "showall", label: "Arată tot", key: "Shift+H", hint: "Readuce tot ce e ascuns", icon: "showall" },
  { id: "views", label: "Vederi salvate", hint: "Camera și barele ascunse, salvate cu un nume", icon: "views" },
  { id: "section", label: "Plan de secțiune", hint: "Taie modelul cu un plan pe care îl tragi", icon: "section" },
  { id: "check", label: "Verifică modelul", hint: "Noduri nelegate, bare suprapuse, zone instabile", icon: "check", also: "erori mecanism" },
  { id: "joints", label: "Îmbinări", hint: "Creează sau arată îmbinările din toate nodurile", icon: "joints", also: "noduri plăci creează toate" },
  { id: "table", label: "Tabel", hint: "Noduri, bare și încărcări ca în Excel, sub model", icon: "table", also: "excel noduri bare" },
  { id: "cuts", label: "Listă de debitare", hint: "Bucățile, cu lungimile reale și unghiurile tăieturilor", icon: "cuts", also: "debitare tăieturi" },
  { id: "saf", label: "Export SAF", hint: "Modelul de calcul ca fișier pentru FEM-Design, SCIA Engineer sau AxisVM", icon: "excel", also: "fem-design scia axisvm rfem export" },
  { id: "sections", label: "Secțiuni", hint: "Adaugă sau modifică secțiunile din model", icon: "sections", also: "material lemn" },
  { id: "template", label: "Șablon", hint: "Garaj, foișor, carport, terasă, mansardă", icon: "template", also: "garaj foișor carport terasă" },
  { id: "dxf", label: "Import DXF", hint: "Barele din linii DXF, pe straturi", icon: "dxf", also: "autocad dwg" },
  { id: "excel", label: "Din Excel", hint: "Structura dintr-o listă de noduri și bare", icon: "excel" },
  { id: "backdrop", label: "Fundal DXF / IFC", hint: "Desen sau model de fundal, de care te prinzi", icon: "backdrop", also: "plan arhitect" },
  { id: "sizing", label: "Dimensionează", hint: "Alege cea mai mică secțiune care trece sub un prag de utilizare", icon: "calc", also: "secțiuni automat" },
  { id: "variants", label: "Variante", hint: "Aceeași structură cu alt interax, altă secțiune sau altă clasă de lemn", icon: "copy", also: "compară" },
  { id: "undo", label: "Anulează", key: "Ctrl+Z", hint: "Înapoi cu un pas", icon: "undo" },
  { id: "redo", label: "Reface", key: "Ctrl+Y", hint: "Pune la loc pasul anulat", icon: "redo" },
];

export const command = (id: string): Command => COMMANDS.find((c) => c.id === id)!;
export const commandOfTool = (t: Tool): Command => COMMANDS.find((c) => c.tool === t)!;

export type Group = { id: string; label: string; icon: IconName; ids: string[] };
export const RAIL_TOP = ["select", "box"];
export const RAIL_END = ["measure", "filter"];
export const GROUPS: Group[] = [
  { id: "bars", label: "Bare", icon: "post", ids: ["post", "beam", "brace", "bar", "fill", "node", "sections"] },
  { id: "shell", label: "Acoperiș și pereți", icon: "roof", ids: ["roof", "wall", "deck", "hole"] },
  { id: "loads", label: "Încărcări", icon: "load", ids: ["surface", "load", "climate"] },
  { id: "edit", label: "Modifică", icon: "move", ids: ["move", "copy", "rotate", "mirror", "stretch", "extend", "trim", "split", "align", "connect"] },
  { id: "source", label: "Import și șabloane", icon: "dxf", ids: ["template", "dxf", "excel", "backdrop"] },
  { id: "check", label: "Verificare și liste", icon: "check", ids: ["check", "joints", "table", "cuts", "saf", "sizing", "variants"] },
];

/** Unealta pentru o literă apăsată */
const BY_KEY = new Map(COMMANDS.filter((c) => c.tool && c.key).map((c) => [c.key!.toLowerCase(), c.tool!]));
export const toolOfKey = (k: string): Tool | undefined => BY_KEY.get(k.toLowerCase());

const plain = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
/** Comenzile care conțin toate cuvintele căutate, fără diacritice; întâi cele cu numele care începe așa */
export function findCommands(q: string): Command[] {
  const words = plain(q).split(/\s+/).filter(Boolean);
  const score = (c: Command) => {
    const l = plain(c.label), all = plain(`${c.label} ${c.hint} ${c.also ?? ""}`);
    if (!words.every((w) => all.includes(w))) return -1;
    return !words.length ? 0 : l.startsWith(words[0]) ? 3 : words.every((w) => l.includes(w)) ? 2 : 1;
  };
  return COMMANDS.map((c, i) => ({ c, i, s: score(c) })).filter((x) => x.s >= 0).sort((a, b) => b.s - a.s || a.i - b.i).map((x) => x.c);
}
