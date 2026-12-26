// Breviarul ca document Word: documentul de pe ecran (HTML) e parcurs și descris ca listă de
// paragrafe, tabele și imagini, din care Rust (`crates/wc-docx`) scrie fișierul .docx.
//
// Parcurgerea nu știe nimic despre capitolele breviarului: se ia după cum arată fiecare element
// pe ecran (bloc, rând flex, grilă, tabel, desen), așa că tot ce se adaugă în breviar ajunge și
// în Word fără nimic în plus. Desenele (SVG) intră ca imagini PNG.

export type DocxAlign = "left" | "center" | "right";
export interface DocxRun { text: string; bold?: boolean; italic?: boolean; sub?: boolean; sup?: boolean; color?: string; size?: number; font?: string }
export interface DocxParagraph {
  type: "paragraph"; runs: DocxRun[]; heading?: number; align?: DocxAlign; space_before?: number; indent?: number;
  keep_next?: boolean; page_break_before?: boolean; tab_right?: number; border_top?: boolean; border_bottom?: boolean;
}
export interface DocxCell { blocks: DocxBlock[]; span?: number; shade?: string }
export interface DocxTable { type: "table"; columns: number[]; rows: { cells: DocxCell[]; header?: boolean; height?: number }[]; borders?: boolean; space_before?: number; indent?: number }
export interface DocxImage { type: "image"; data: string; format: "png" | "jpeg"; width: number; height: number; align?: DocxAlign; space_before?: number }
export type DocxBlock = DocxParagraph | DocxTable | DocxImage | { type: "page_break" };
export interface DocxDocument { title: string; header_left: string; header_right: string; footer_left: string; cover: boolean; blocks: DocxBlock[] }

const MM = 25.4 / 96; // un pixel CSS în milimetri
const PT = 0.75; // un pixel CSS în puncte
/** Lățimea textului pe pagina A4 a breviarului [mm] (210 − 18 − 14). */
const TEXT_WIDTH = 178;
/** Mărimea textului obișnuit din document [pt]: doar abaterile de la ea se scriu. */
const BASE_SIZE = 10;
/** De câte ori mai deasă decât ecranul e imaginea unui desen (≈ 290 dpi la tipar). */
const IMAGE_SCALE = 3;

/** Unde se pun blocurile și ce se ține minte între ele. */
interface Flow {
  out: DocxBlock[];
  /** Marginea stângă și lățimea locului în care curge textul [px] */
  left: number;
  width: number;
  /** Marginea de jos a ultimului bloc pus [px], pentru spațiul dintre blocuri */
  bottom: number | null;
  /** Blocul următor începe pe pagină nouă / are linie deasupra */
  pageBreak: boolean;
  borderTop: boolean;
  /** Desenele de transformat în imagini, cu locul lor */
  images: { el: Element; block: DocxImage }[];
}

const visible = (cs: CSSStyleDeclaration) => cs.display !== "none" && cs.visibility !== "hidden";
const isMedia = (el: Element) => el instanceof SVGSVGElement || el instanceof HTMLImageElement || el instanceof HTMLCanvasElement;
const HEADINGS: Record<string, number> = { H1: 1, H2: 2, H3: 3, H4: 4, H5: 5, H6: 5 };

/** Elementul curge în rând cu textul (nu face bloc propriu)? */
function inline(el: Element): boolean {
  if (isMedia(el) || el instanceof HTMLTableElement) return false;
  const d = getComputedStyle(el).display;
  return d.startsWith("inline") || d === "contents";
}

/** Are doar text și elemente în rând (poate fi un singur paragraf)? */
const onlyInline = (el: Element): boolean => [...el.children].every((c) => !visible(getComputedStyle(c)) || (inline(c) && onlyInline(c)));

function hex(css: string): string | null {
  const m = css.match(/rgba?\(([^)]+)\)/);
  if (!m) return null;
  const [r, g, b, a = 1] = m[1].split(/[,/ ]+/).filter(Boolean).map(Number);
  if (a < 0.05) return null;
  // culorile pe jumătate transparente se amestecă cu albul hârtiei
  const mix = (v: number) => Math.round(v * a + 255 * (1 - a));
  return [r, g, b].map((v) => mix(v).toString(16).padStart(2, "0")).join("").toUpperCase();
}

/** Culoarea textului, dacă nu e negrul obișnuit. */
function textColor(cs: CSSStyleDeclaration): string | undefined {
  const c = hex(cs.color);
  if (!c) return undefined;
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(c.slice(i, i + 2), 16));
  return Math.max(r, g, b) < 0x30 ? undefined : c;
}

/** Fondul unei celule, dacă nu e alb. */
function shade(...els: Element[]): string | undefined {
  for (const el of els) {
    const c = hex(getComputedStyle(el).backgroundColor);
    if (c && c !== "FFFFFF") return c;
  }
  return undefined;
}

function fontOf(cs: CSSStyleDeclaration): string | undefined {
  const f = cs.fontFamily.toLowerCase();
  if (/mono|consolas|courier/.test(f.split(",")[0])) return "Consolas";
  if (f.startsWith("cambria") || f.startsWith('"cambria')) return "Cambria Math";
  return undefined;
}

function styleOf(el: Element, base: DocxRun): DocxRun {
  const cs = getComputedStyle(el);
  const sub = el.tagName === "SUB" || cs.verticalAlign === "sub";
  const sup = el.tagName === "SUP" || cs.verticalAlign === "super";
  const run: DocxRun = { text: "" };
  if (Number(cs.fontWeight) >= 600) run.bold = true;
  if (cs.fontStyle === "italic") run.italic = true;
  const color = textColor(cs);
  if (color) run.color = color;
  const font = fontOf(cs);
  if (font) run.font = font;
  if (sub || base.sub) run.sub = true;
  else if (sup || base.sup) run.sup = true;
  // indicii sunt micșorați de Word; mărimea lor e a textului de bază
  const size = sub || sup ? base.size : Math.round(parseFloat(cs.fontSize) * PT * 2) / 2;
  if (size !== undefined && Math.abs(size - BASE_SIZE) > 0.3) run.size = size;
  return run;
}

/** Textul unui nod, bucată cu bucată, cu aspectul fiecăreia. */
function runsOf(node: Node, style: DocxRun, out: DocxRun[]) {
  if (node.nodeType === Node.TEXT_NODE) {
    let text = (node.textContent ?? "").replace(/\s+/g, " ");
    if (!text) return;
    const parent = node.parentElement;
    if (parent && getComputedStyle(parent).textTransform === "uppercase") text = text.toLocaleUpperCase("ro");
    out.push({ ...style, text });
    return;
  }
  if (!(node instanceof Element)) return;
  if (node.tagName === "BR") {
    out.push({ ...style, text: "\n" });
    return;
  }
  if (!visible(getComputedStyle(node)) || isMedia(node)) return;
  const own = styleOf(node, style);
  for (const child of node.childNodes) runsOf(child, own, out);
}

const sameLook = (a: DocxRun, b: DocxRun) =>
  !!a.bold === !!b.bold && !!a.italic === !!b.italic && !!a.sub === !!b.sub && !!a.sup === !!b.sup && a.color === b.color && a.size === b.size && a.font === b.font;

/** Lipește bucățile cu același aspect și curăță spațiile de la capete și cele duble. */
function tidy(runs: DocxRun[]): DocxRun[] {
  const out: DocxRun[] = [];
  for (const r of runs) {
    const last = out[out.length - 1];
    if (last && sameLook(last, r)) last.text += r.text;
    else out.push({ ...r });
  }
  for (let i = 0; i < out.length; i++) {
    const before = i ? out[i - 1].text : "";
    // un spațiu după alt spațiu, după tab sau la început de rând nu se vede în HTML
    if (!before || /[\s]$/.test(before)) out[i].text = out[i].text.replace(/^ +/, "");
    out[i].text = out[i].text.replace(/ {2,}/g, " ").replace(/ ?([\n\t]) ?/g, "$1");
  }
  while (out.length && !out[out.length - 1].text.trim()) out.pop();
  if (out.length) out[out.length - 1].text = out[out.length - 1].text.replace(/\s+$/, "");
  return out.filter((r) => r.text);
}

const alignOf = (cs: CSSStyleDeclaration): DocxAlign | undefined =>
  cs.textAlign === "center" ? "center" : cs.textAlign === "right" || cs.textAlign === "end" ? "right" : undefined;

/** Spațiul de deasupra unui bloc [pt] și ce mai are de ținut minte fluxul după el. */
function place(flow: Flow, rect: DOMRect): { space_before?: number; page_break_before?: boolean; border_top?: boolean } {
  const gap = flow.bottom === null || flow.pageBreak ? 0 : Math.max(0, rect.top - flow.bottom) * PT;
  const at: ReturnType<typeof place> = {};
  if (gap > 0.7) at.space_before = Math.round(gap * 2) / 2;
  if (flow.pageBreak) at.page_break_before = true;
  if (flow.borderTop) at.border_top = true;
  flow.pageBreak = false;
  flow.borderTop = false;
  flow.bottom = rect.bottom;
  return at;
}

/** Un paragraf din conținutul în rând al lui `source` (sau din nodurile date). */
function paragraph(flow: Flow, owner: Element, nodes: Iterable<Node>, rect: DOMRect, extra: Partial<DocxParagraph> = {}) {
  const base = styleOf(owner, { text: "" });
  const runs: DocxRun[] = [];
  for (const n of nodes) runsOf(n, base, runs);
  const clean = tidy(runs);
  if (!clean.length) return;
  const cs = getComputedStyle(owner);
  const p: DocxParagraph = { type: "paragraph", runs: clean, ...place(flow, rect), ...extra };
  const heading = HEADINGS[owner.tagName];
  if (heading) p.heading = heading;
  const align = alignOf(cs);
  if (align) p.align = align;
  else {
    const indent = (rect.left - flow.left + parseFloat(cs.paddingLeft)) * MM;
    if (indent > 1) p.indent = Math.round(indent * 10) / 10;
  }
  if (cs.breakAfter === "avoid") p.keep_next = true;
  if (parseFloat(cs.borderBottomWidth) >= 1 && owner.tagName !== "TD" && owner.tagName !== "TH") p.border_bottom = true;
  flow.out.push(p);
}

function image(flow: Flow, el: Element) {
  const rect = el.getBoundingClientRect();
  if (rect.width < 2 || rect.height < 2) return;
  const fit = Math.min(1, flow.width / rect.width);
  const at = place(flow, rect);
  if (at.page_break_before) flow.out.push({ type: "page_break" });
  const block: DocxImage = { type: "image", data: "", format: "png", width: rect.width * fit * MM, height: rect.height * fit * MM, align: "center" };
  if (at.space_before) block.space_before = at.space_before;
  flow.images.push({ el, block });
  flow.out.push(block);
}

/** Fluxul dintr-o celulă: aceleași imagini, alt loc. */
const cellFlow = (flow: Flow, rect: DOMRect): Flow => ({ out: [], left: rect.left, width: rect.width, bottom: null, pageBreak: false, borderTop: false, images: flow.images });

/** Lățimile coloanelor [mm], aduse la lățimea locului dacă îl depășesc. */
function columnsMm(widthsPx: number[], flow: Flow): number[] {
  const total = widthsPx.reduce((a, b) => a + b, 0) || 1;
  const k = Math.min(1, flow.width / total) * MM;
  return widthsPx.map((w) => Math.round(w * k * 100) / 100);
}

function table(flow: Flow, el: HTMLTableElement) {
  const rows = [...el.rows].filter((r) => visible(getComputedStyle(r)));
  if (!rows.length) return;
  const count = Math.max(...rows.map((r) => [...r.cells].reduce((n, c) => n + c.colSpan, 0)));
  // lățimile: din rândul cu toate coloanele despărțite; altfel egale
  const full = rows.find((r) => r.cells.length === count);
  const rect = el.getBoundingClientRect();
  const widths = full ? [...full.cells].map((c) => c.getBoundingClientRect().width) : Array(count).fill(rect.width / count);
  const first = rows.find((r) => r.parentElement?.tagName !== "THEAD")?.cells[0] ?? rows[0].cells[0];
  const at = place(flow, rect);
  if (at.page_break_before) flow.out.push({ type: "page_break" });
  const t: DocxTable = { type: "table", columns: columnsMm(widths, flow), rows: [], borders: !!first && parseFloat(getComputedStyle(first).borderBottomWidth) > 0 };
  if (at.space_before) t.space_before = at.space_before;
  const indent = (rect.left - flow.left) * MM;
  if (indent > 1) t.indent = Math.round(indent * 10) / 10;
  // un rând mai înalt decât textul lui (loc de semnătură) își păstrează înălțimea
  const tall = (r: HTMLTableRowElement) => {
    const h = r.getBoundingClientRect().height;
    const line = parseFloat(getComputedStyle(r.cells[0] ?? r).lineHeight) || 16;
    return h > 2.2 * line && [...r.cells].some((c) => !c.textContent?.trim()) ? { height: Math.round(h * MM * 10) / 10 } : {};
  };
  for (const r of rows) {
    const cells: DocxCell[] = [...r.cells].map((c) => {
      const inner = cellFlow(flow, c.getBoundingClientRect());
      const cs = getComputedStyle(c);
      inner.left += parseFloat(cs.paddingLeft);
      inner.width -= parseFloat(cs.paddingLeft) + parseFloat(cs.paddingRight);
      children(inner, c);
      const cell: DocxCell = { blocks: inner.out };
      if (c.colSpan > 1) cell.span = c.colSpan;
      const fill = shade(c, r);
      if (fill) cell.shade = fill;
      return cell;
    });
    t.rows.push(r.parentElement?.tagName === "THEAD" ? { cells, header: true } : { cells, ...tall(r) });
  }
  flow.out.push(t);
}

/** Copiii unui element așezați pe coloane (rând flex cu blocuri, grilă): tabel fără linii. */
function layoutTable(flow: Flow, el: Element, kids: Element[], perRow: number) {
  const rect = el.getBoundingClientRect();
  const at = place(flow, rect);
  if (at.page_break_before) flow.out.push({ type: "page_break" });
  const head = kids.slice(0, perRow).map((k) => k.getBoundingClientRect());
  // lățimea unei coloane merge până la începutul celei următoare (cu tot cu spațiul dintre ele)
  const widths = head.map((r, i) => (i + 1 < head.length ? head[i + 1].left - r.left : rect.right - r.left));
  const t: DocxTable = { type: "table", columns: columnsMm(widths, flow), rows: [] };
  if (at.space_before) t.space_before = at.space_before;
  for (let i = 0; i < kids.length; i += perRow) {
    t.rows.push({
      cells: kids.slice(i, i + perRow).map((k) => {
        const inner = cellFlow(flow, k.getBoundingClientRect());
        block(inner, k);
        return { blocks: inner.out };
      }),
    });
  }
  flow.out.push(t);
}

/** Rând flex doar cu text: un paragraf; ultimul copil merge în dreapta dacă așa e pe ecran. */
function flexLine(flow: Flow, el: Element, kids: Element[], cs: CSSStyleDeclaration) {
  const rect = el.getBoundingClientRect();
  const spread = kids.length > 1 && (cs.justifyContent === "space-between" || kids.some((k) => Number(getComputedStyle(k).flexGrow) > 0));
  const base = styleOf(el, { text: "" });
  const runs: DocxRun[] = [];
  kids.forEach((k, i) => {
    if (i) runs.push({ ...base, text: spread && i === kids.length - 1 ? "\t" : cs.flexWrap === "wrap" ? "\u2003" : "  " });
    runsOf(k, base, runs);
  });
  const clean = tidy(runs);
  if (!clean.length) return;
  const p: DocxParagraph = { type: "paragraph", runs: clean, ...place(flow, rect) };
  const heading = kids.map((k) => HEADINGS[k.tagName]).find(Boolean);
  if (heading) p.heading = heading;
  if (spread) p.tab_right = Math.round((rect.right - flow.left) * MM * 10) / 10;
  const indent = (rect.left - flow.left) * MM;
  if (indent > 1) p.indent = Math.round(indent * 10) / 10;
  if (cs.breakAfter === "avoid" || cs.breakInside === "avoid") p.keep_next = true;
  flow.out.push(p);
}

/** Conținutul unui element: textul dintre blocuri devine paragraf, blocurile se parcurg pe rând. */
function children(flow: Flow, el: Element) {
  let pending: Node[] = [];
  const flush = () => {
    if (!pending.length) return;
    const range = document.createRange();
    range.setStartBefore(pending[0]);
    range.setEndAfter(pending[pending.length - 1]);
    const rect = range.getBoundingClientRect();
    paragraph(flow, el, pending, rect.height ? rect : el.getBoundingClientRect());
    pending = [];
  };
  for (const child of el.childNodes) {
    if (child instanceof Element && !inline(child)) {
      flush();
      block(flow, child);
    } else if (child.nodeType === Node.TEXT_NODE ? child.textContent?.trim() : child instanceof Element) {
      pending.push(child);
    }
  }
  flush();
}

/** Un element care face bloc propriu. */
function block(flow: Flow, el: Element) {
  const cs = getComputedStyle(el);
  if (!visible(cs)) return;
  if (cs.breakBefore === "page") flow.pageBreak = flow.out.length > 0 || flow.pageBreak;
  if (isMedia(el)) image(flow, el);
  else if (el instanceof HTMLTableElement) table(flow, el);
  else if (el.tagName === "UL" || el.tagName === "OL") {
    [...el.children].forEach((li, i) => {
      const mark = document.createTextNode(el.tagName === "OL" ? `${i + 1}. ` : "• ");
      paragraph(flow, li, [mark, ...li.childNodes], li.getBoundingClientRect(), { indent: 3 });
    });
  } else {
    const kids = [...el.children].filter((k) => visible(getComputedStyle(k)));
    const row = cs.display.endsWith("flex") && !cs.flexDirection.startsWith("column");
    const grid = cs.display.endsWith("grid") ? cs.gridTemplateColumns.split(" ").filter(Boolean).length : 0;
    if (parseFloat(cs.borderTopWidth) >= 0.5 && !row && kids.length) flow.borderTop = true;
    if (row && kids.length && kids.every((k) => !isMedia(k) && !(k instanceof HTMLTableElement) && onlyInline(k))) flexLine(flow, el, kids, cs);
    else if (row && kids.length > 1) layoutTable(flow, el, kids, kids.length);
    else if (grid > 1 && kids.length > 1) layoutTable(flow, el, kids, grid);
    else if (onlyInline(el)) paragraph(flow, el, el.childNodes, el.getBoundingClientRect());
    else children(flow, el);
    flow.borderTop = false;
    // spațiul de sub conținut (padding, înălțime minimă) rămâne al blocului
    if (flow.bottom !== null) flow.bottom = Math.max(flow.bottom, el.getBoundingClientRect().bottom - parseFloat(cs.paddingBottom));
  }
  if (cs.breakAfter === "page") flow.pageBreak = true;
}

// ---- desenele ca imagini ----

/** Proprietățile care dau aspectul unui desen SVG și care pot veni din foile de stil ale aplicației. */
const SVG_STYLE = ["fill", "fill-opacity", "stroke", "stroke-width", "stroke-dasharray", "stroke-linecap", "stroke-linejoin", "stroke-opacity", "opacity", "font-family", "font-size", "font-weight", "font-style", "text-anchor", "dominant-baseline", "letter-spacing", "visibility", "display", "paint-order"];

/** Desenul cu aspectul scris pe fiecare element, ca să arate la fel și rupt de pagină. */
function standaloneSvg(svg: SVGSVGElement, width: number, height: number): string {
  const copy = svg.cloneNode(true) as SVGSVGElement;
  const from = [svg, ...svg.querySelectorAll("*")];
  const to = [copy, ...copy.querySelectorAll("*")];
  from.forEach((src, i) => {
    const cs = getComputedStyle(src);
    const dst = to[i] as SVGElement;
    for (const prop of SVG_STYLE) dst.style.setProperty(prop, cs.getPropertyValue(prop));
  });
  copy.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  copy.setAttribute("width", String(width));
  copy.setAttribute("height", String(height));
  copy.style.removeProperty("display");
  return new XMLSerializer().serializeToString(copy);
}

const loadImage = (src: string) =>
  new Promise<HTMLImageElement>((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error("un desen nu s-a putut transforma în imagine"));
    img.src = src;
  });

/** Conținutul unei imagini ca PNG (sau JPEG, dacă așa e deja), base64. */
async function rasterize(el: Element): Promise<{ data: string; format: "png" | "jpeg" }> {
  const rect = el.getBoundingClientRect();
  if (el instanceof HTMLImageElement) {
    const m = el.src.match(/^data:image\/(png|jpeg);base64,(.*)$/s);
    if (m) return { format: m[1] as "png" | "jpeg", data: m[2] };
  }
  const source = el instanceof SVGSVGElement ? await loadImage(`data:image/svg+xml;charset=utf-8,${encodeURIComponent(standaloneSvg(el, rect.width, rect.height))}`) : (el as HTMLImageElement | HTMLCanvasElement);
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(rect.width * IMAGE_SCALE));
  canvas.height = Math.max(1, Math.round(rect.height * IMAGE_SCALE));
  const ctx = canvas.getContext("2d")!;
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.drawImage(source, 0, 0, canvas.width, canvas.height);
  return { format: "png", data: canvas.toDataURL("image/png").split(",")[1] };
}

/**
 * Documentul Word pentru breviarul afișat în `paper` (elementul cu pagina de pe ecran).
 * `head` = textele din antetul și subsolul paginilor.
 */
export async function reportToDocx(paper: HTMLElement, head: { title: string; left: string; right: string; footer: string; cover: boolean }): Promise<DocxDocument> {
  const root = paper.querySelector(".report-doc") ?? paper;
  const rect = root.getBoundingClientRect();
  // prima pagină păstrează și spațiul de deasupra primului rând (titlul copertei, la mijloc)
  const flow: Flow = { out: [], left: rect.left, width: TEXT_WIDTH / MM, bottom: rect.top, pageBreak: false, borderTop: false, images: [] };
  children(flow, root);
  // pe rând, ca să nu stea toate imaginile deodată în memorie
  for (const { el, block } of flow.images) Object.assign(block, await rasterize(el));
  return { title: head.title, header_left: head.left, header_right: head.right, footer_left: head.footer, cover: head.cover, blocks: flow.out };
}
