// Pereți și planșee ca piese: montanți, tălpi, goluri cu buiandrugi, rigle, diagonale, grinzi, podină.
// Aceleași poziții ca în desenul peretelui (WallDrawing) și în vederea 3D a clădirii.
import { add, scale, type V3 } from "../structure/structure3d";
import type { FloorState, WallState } from "../project.svelte";
import type { FloorKind, FloorSpec, MemberDesign, WallAnalysis, WallSpec } from "../types";
import { inOpening, studPositions } from "../wall/wallGeometry";
import { fastenerHw } from "./hardware";
import { prism, plies } from "./parts";
import type { Hardware, PanelArea, Part } from "./types";

/** Reperul local: x în lungul peretelui, y pe grosime, z în sus */
export interface Frame { o: V3; ux: V3; uy: V3 }
export const at = (f: Frame, x: number, y: number, z: number): V3 => add(add(add(f.o, scale(f.ux, x)), scale(f.uy, y)), [0, 0, z]);
const UP: V3 = [0, 0, 1];

interface Built { parts: Part[]; panels: PanelArea[]; hardware: Hardware[]; notes: string[] }
/** `straps` = benzile metalice, doar pentru desen (în extras sunt la feronerie) */
interface BuiltWall extends Built { straps: Part[] }

/** Cotele intermediare la pasul dat (ca în desenul peretelui) */
function levels(h: number, a: number | null | undefined, equal: boolean): number[] {
  if (!a || a <= 0.05 || a >= h) return [];
  const n = equal ? Math.max(1, Math.round(h / a)) : Math.floor(h / a + 1e-6);
  const step = equal ? h / n : a;
  return Array.from({ length: n }, (_, k) => (k + 1) * step).filter((y) => y > 1e-6 && y < h - 1e-6);
}

export function wallParts(ws: WallState, f: Frame, an: WallAnalysis | null): BuiltWall {
  const w: WallSpec = ws.wall;
  const straps: Part[] = [];
  const parts: Part[] = [], panels: PanelArea[] = [], hardware: Hardware[] = [], notes: string[] = [];
  const m = w.members, L = w.length, H = w.height;
  const sb = m.stud.section.b / 1000;
  const layers = Math.max(1, w.top_plate_layers ?? 1);
  const tp = (m.top_plate.section.h / 1000) * layers, bp = m.bottom_plate.section.h / 1000;
  const dbl = w.frame?.kind === "double" ? w.frame : null;
  // fețele: pozițiile pe grosime ale cadrelor
  const ys = dbl ? [-1, 1].map((s) => (s * (dbl.thickness - m.stud.section.h)) / 2000) : [0];
  const face = (y: number) => (dbl ? (y < 0 ? " · fața 1" : " · fața 2") : "");
  const vert = (name: string, group: string, md: MemberDesign, x: number, z0: number, z1: number, y: number) => {
    if (z1 - z0 > 0.02) parts.push(prism(name + face(y), group, md, at(f, x, y, z0), at(f, x, y, z1), scale(f.uy, -1)));
  };
  const horiz = (name: string, group: string, md: MemberDesign, x0: number, x1: number, z: number, y: number) => {
    if (x1 - x0 > 0.02) parts.push(prism(name + face(y), group, md, at(f, x0, y, z), at(f, x1, y, z), UP));
  };

  // montanții curenți: la capete `end_studs`, la îmbinarea modulelor câte `studs_per_face` pe față
  const xs = studPositions(w);
  xs.forEach((x, i) => {
    if (inOpening(w, x)) return;
    const end = i === 0 || i === xs.length - 1;
    const n = end ? Math.max(1, w.end_studs) : Math.max(1, dbl?.studs_per_face ?? 1);
    for (const y of ys) {
      for (let k = 0; k < n; k++) {
        const xc = end ? x + sb / 2 + (i === 0 ? k : -k) * sb : x + sb / 2 + (k - (n - 1) / 2) * sb;
        vert(`Montant ${i + 1}`, "Montanți", m.stud, xc, bp, H - tp, y);
      }
    }
  });

  // tălpile; cea de jos se întrerupe la uși
  const doors = w.openings.filter((o) => (o.sill ?? 0) <= bp + 1e-6).sort((a, b) => a.x - b.x);
  for (const y of ys) {
    for (let k = 0; k < layers; k++) horiz(`Talpă superioară${layers > 1 ? ` ${k + 1}` : ""}`, "Tălpi", m.top_plate, 0, L, H - (m.top_plate.section.h / 1000) * (k + 0.5), y);
    let x0 = 0;
    for (const o of doors) { horiz("Talpă inferioară", "Tălpi", m.bottom_plate, x0, o.x, bp / 2, y); x0 = Math.min(o.x + o.width, L); }
    horiz("Talpă inferioară", "Tălpi", m.bottom_plate, x0, L, bp / 2, y);
  }

  // golurile
  w.openings.forEach((o, i) => {
    const tag = `gol ${i + 1}`;
    let top = o.height; // fața de sus a buiandrugului
    if (o.vierendeel) {
      const v = o.vierendeel;
      const lt = Math.max(1, v.chord_layers), lb = Math.max(1, v.bottom_chord_layers ?? v.chord_layers), lm = Math.max(1, v.mid_chord_layers ?? lt + lb);
      const bc = v.bottom_chord ?? v.chord;
      const depths = [v.depth, ...(v.upper_rows ?? []).map((r) => r.depth)];
      const fields = [v.panels, ...(v.upper_rows ?? []).map((r) => r.panels ?? v.panels)].map((n) => Math.max(1, n));
      const nr = depths.length;
      const x0 = o.x - sb * o.jack_studs, len = o.width + 2 * sb * o.jack_studs;
      const el = Math.max(0, v.over_modules?.left ?? 0), er = Math.max(0, v.over_modules?.right ?? 0);
      const zs = depths.reduce((a, d) => [...a, a[a.length - 1] + d], [o.height + ((bc.section.h / 1000) * lb) / 2]);
      const hOf = (l: number) => (l === 0 ? (bc.section.h / 1000) * lb : (v.chord.section.h / 1000) * (l === nr ? lt : lm));
      zs.forEach((z, l) => {
        const md = l === 0 ? bc : v.chord, n = l === 0 ? lb : l === nr ? lt : lm, h = md.section.h / 1000;
        for (const y of ys) for (let k = 0; k < n; k++) horiz(`Talpă buiandrug ${tag}`, "Buiandrugi", md, x0 - el, x0 + len + er, z + (k - (n - 1) / 2) * h, y);
      });
      depths.forEach((_, r) => {
        const z0 = zs[r] + hOf(r) / 2, z1 = zs[r + 1] - hOf(r + 1) / 2;
        const pw = v.post.section.b / 1000, a = x0 + (sb * o.jack_studs) / 2, stepX = (len - sb * o.jack_studs) / fields[r];
        const px = (j: number) => Math.min(Math.max(a + j * stepX, x0 + pw / 2), x0 + len - pw / 2);
        const posts = Array.from({ length: fields[r] + 1 }, (_, j) => px(j));
        if (el > 0) posts.push(x0 - el + pw / 2);
        if (er > 0) posts.push(x0 + len + er - pw / 2);
        for (const y of ys) {
          for (const x of posts) vert(`Montant buiandrug ${tag}`, "Buiandrugi", v.post, x, z0, z1, y);
          if (v.diagonals) for (let j = 0; j < fields[r]; j++) {
            if (2 * j + 1 === fields[r]) continue;
            const down = (v.diagonals.pattern === "pratt") === (2 * j + 1 < fields[r]);
            parts.push(prism(`Diagonală buiandrug ${tag}${face(y)}`, "Diagonale", v.diagonals.member, at(f, px(down ? j + 1 : j), y, z0), at(f, px(down ? j : j + 1), y, z1), f.uy));
            hardware.push(fastenerHw(v.diagonals.fastener, 2 * v.diagonals.count, `diagonale buiandrug ${tag}`));
          }
          if (v.joint.kind === "screwed" && v.screws) hardware.push(fastenerHw(v.screws.fastener, posts.length * 2 * 2 * v.screws.per_row, `noduri buiandrug ${tag}`));
        }
      });
      top = zs[nr] + hOf(nr) / 2;
    } else {
      const h = m.lintel.section.h / 1000;
      horiz(`Buiandrug ${tag}`, "Buiandrugi", m.lintel, o.x - sb * o.jack_studs, o.x + o.width + sb * o.jack_studs, o.height + h / 2, 0);
      top = o.height + h;
    }
    const sill = o.sill ?? 0;
    for (const y of ys) {
      for (const s of [-1, 1]) {
        const e = s < 0 ? o.x : o.x + o.width;
        for (let k = 0; k < o.jack_studs; k++) vert(`Montant scurt ${tag}`, "Montanți", m.stud, e + s * sb * (k + 0.5), bp, o.height, y);
        for (let k = 0; k < o.king_studs; k++) vert(`Montant întreg ${tag}`, "Montanți", m.stud, e + s * sb * (o.jack_studs + k + 0.5), bp, H - tp, y);
      }
      // montanții scurți de deasupra buiandrugului și de sub parapet, în pasul peretelui
      const mids = xs.map((x) => x + sb / 2).filter((x) => x > o.x + sb / 2 && x < o.x + o.width - sb / 2);
      for (const x of mids) vert(`Montant peste ${tag}`, "Montanți", m.stud, x, top, H - tp, y);
      if (sill > bp + 1e-6) {
        horiz(`Riglă de parapet ${tag}`, "Rigle", m.bottom_plate, o.x, o.x + o.width, sill - bp / 2, y);
        for (const x of mids) vert(`Montant sub ${tag}`, "Montanți", m.stud, x, bp, sill - bp, y);
      }
    }
  });
  if (w.openings.length) notes.push("montanții scurți de peste și de sub goluri și rigla de parapet sunt adăugați la pasul montanților (nu intră în calcul)");

  // riglele dintre montanți, cu secțiunea montantului
  const rails = levels(H, w.nogging_spacing, false);
  if (rails.length) {
    const cols = xs.map((x) => x + sb / 2);
    for (const z of rails) for (let i = 0; i + 1 < cols.length; i++) {
      const a = cols[i] + sb / 2, b = cols[i + 1] - sb / 2, mid = (a + b) / 2;
      if (w.openings.some((o) => mid > o.x - 0.1 && mid < o.x + o.width + 0.1 && z > (o.sill ?? 0) - 0.05 && z < o.height + 0.3)) continue;
      for (const y of ys) {
        if (b - a > 0.05) parts.push(prism(`Riglă${face(y)}`, "Rigle", m.stud, at(f, a, y, z), at(f, b, y, z), f.uy));
      }
    }
    notes.push("riglele orizontale au secțiunea montanților");
  }
  // șipcile dintre fețele modulului PAECO
  if (dbl && w.face_links) {
    const lk = w.face_links, half = dbl.thickness / 2000;
    const zs = levels(H, lk.spacing ?? w.nogging_spacing ?? H / 3, true);
    let n = 0;
    xs.forEach((x, i) => {
      if (inOpening(w, x)) return;
      const k = i === 0 || i === xs.length - 1 ? 1 : dbl.studs_per_face;
      for (const z of zs) for (let q = 0; q < k; q++) {
        const sgn = k === 1 ? (i === 0 ? 1 : -1) : q === 0 ? -1 : 1;
        const xc = x + sb / 2 + sgn * ((k * sb) / 2 + lk.member.section.b / 2000);
        parts.push(prism("Șipcă între fețe", "Șipci între fețe", lk.member, at(f, xc, -half, z), at(f, xc, half, z), UP));
        n++;
      }
    });
    if (n) hardware.push(fastenerHw(lk.fastener, n * 2 * lk.count, "șipcile dintre fețe"));
  }

  // diafragma din plăci
  const sh = w.sheathing;
  const gross = L * H - w.openings.reduce((a, o) => a + o.width * (o.height - (o.sill ?? 0)), 0);
  for (let k = 0; k < sh.sides; k++) {
    const c = k === 1 && sh.second ? sh.second : { panel: sh.panel, spacing: sh.spacing };
    panels.push({ name: `${c.panel.kind === "osb3" ? "OSB/3" : "Placaj"} ${c.panel.t} mm`, area: gross });
    // pe conturul fiecărei plăci la pasul dat, pe montantul din mijloc la pas dublu
    const per = (2 * (H + sh.panel_width)) / (c.spacing / 1000) + H / ((2 * c.spacing) / 1000);
    hardware.push(fastenerHw(c.panel.fastener, Math.ceil((per * gross) / (sh.panel_width * H)), "plăcile diafragmei"));
  }

  // forțele orizontale: ancore, ancoraje la răsturnare, diagonale
  const rk = w.racking;
  if (rk.enabled) {
    const a = Math.max(0.1, rk.anchor_spacing || 1), e = Math.min(0.2, a / 2, L / 2);
    hardware.push({ ...fastenerHw(rk.anchor, Math.max(1, Math.ceil((L - 2 * e) / a - 1e-6)) + 1, "talpa inferioară"), kind: "anchor" });
    const br = rk.bracing;
    let ties = 0;
    if (br) {
      const n = Math.max(1, br.panels), bw = br.panel_width, left = Math.ceil(n / 2), nb = Math.max(1, br.bays ?? 1);
      const x0s = Array.from({ length: n }, (_, i) => (i < left ? i * bw : L - (i - left + 1) * bw));
      const hb = (H - tp - bp) / nb;
      const nf = dbl ? Math.min(Math.max(1, br.faces), 2) : 1;
      for (const x0 of x0s) for (let k = 0; k < nb; k++) for (const y of ys.slice(0, nf)) {
        const flip = k % 2 === 1, z0 = bp + k * hb;
        const pa = at(f, flip ? x0 + bw : x0, y, z0), pb = at(f, flip ? x0 : x0 + bw, y, z0 + hb);
        if (br.member.kind === "timber") {
          parts.push(prism(`Diagonală${face(y)}`, "Diagonale", br.member.member, pa, pb, f.uy));
          hardware.push(fastenerHw(br.fastener, 2 * br.fastener_count, "diagonalele peretelui"));
        } else {
          const s = br.member.strap, off = y + (y < 0 ? -1 : 1) * (m.stud.section.h / 2000 + s.t / 2000);
          for (const [x1, x2] of [[x0, x0 + bw], [x0 + bw, x0]])
            straps.push(prism(`Bandă metalică${face(y)}`, "Benzi metalice", { material: "", section: { b: s.t, h: s.width } }, at(f, x1, off, z0), at(f, x2, off, z0 + hb), UP));
          hardware.push({ kind: "plate", name: `Bandă metalică ${s.width}×${s.t} mm, L = ${Math.ceil(Math.hypot(bw, hb) * 100) / 100} m`, count: 2, place: "contravântuiri" });
          hardware.push(fastenerHw(br.fastener, 4 * br.fastener_count, "benzile contravântuirii"));
        }
      }
      ties = br.whole_wall && L > bw ? 2 : 2 * n;
      if (br.module_joint && dbl) {
        const inner = xs.filter((x, i) => i > 0 && i < xs.length - 1 && !inOpening(w, x)).length;
        hardware.push(fastenerHw(br.module_joint.fastener, inner * ys.length * (Math.floor(H / br.module_joint.spacing) + 1), "îmbinarea modulelor"));
      }
    } else if (an?.racking) ties = 2 * an.racking.segments.length;
    if (ties) {
      hardware.push({ kind: "plate", name: `Plăcuță de ancoraj, tablă ${rk.hold_down_plate_t} mm, ${rk.hold_down_count} găuri Ø${rk.hold_down.d}`, count: ties, place: "ancoraj la răsturnare" });
      hardware.push(fastenerHw(rk.hold_down, ties * rk.hold_down_count, "ancoraj la răsturnare"));
    }
  }
  // rigla de bordaj a planșeului prins pe fața peretelui
  const fl = ws.floor;
  if (fl?.on_face && fl.ledger) {
    const h = fl.ledger.member.section.h / 1000, y = (dbl ? dbl.thickness : m.stud.section.h) / 2000 + fl.ledger.member.section.b / 2000;
    parts.push(prism("Riglă de bordaj", "Rigle de bordaj", fl.ledger.member, at(f, 0, y, H - h / 2), at(f, L, y, H - h / 2), UP));
    hardware.push(fastenerHw(fl.ledger.fastener, fl.ledger.count * xs.length, "rigla de bordaj (pe fiecare montant)"));
  }
  return { parts, panels, hardware, notes, straps };
}

/** Planșeul în dreptunghiul dat: `ux` pe direcția deschiderii, `uy` pe lățime, originea într-un colț, la cota de jos */
export function floorParts(fs: FloorState, f: Frame, length: number, width: number): Built {
  const fl = fs.floor as FloorSpec & FloorKind;
  const parts: Part[] = [], panels: PanelArea[] = [], hardware: Hardware[] = [], notes: string[] = [];
  const jb = fl.joist.section.b / 1000, jh = fl.joist.section.h / 1000;
  const n = Math.max(1, Math.ceil((width - jb) / Math.max(fl.spacing, 0.05) - 1e-6));
  const rows = Array.from({ length: n + 1 }, (_, i) => jb / 2 + ((width - jb) * i) / n);

  if (fl.kind === "panel") {
    const g = fl.girder ?? null;
    const thick = g ? g.thickness / 1000 : jh + fl.top.section.h / 1000 + 0.1;
    const th = fl.top.section.h / 1000;
    rows.forEach((y, i) => {
      const k = i === 0 || i === n ? Math.max(1, Math.round(fl.per_face / 2)) : fl.per_face;
      parts.push(...plies(prism(`Panou ${i + 1} · jos`, "Grinzi de planșeu", fl.joist, at(f, 0, y, jh / 2), at(f, length, y, jh / 2), UP), k));
      parts.push(...plies(prism(`Panou ${i + 1} · sus`, "Grinzi de planșeu", fl.top, at(f, 0, y, thick - th / 2), at(f, length, y, thick - th / 2), UP), k));
      if (g) {
        const m = Math.max(1, Math.round(length / g.post_spacing));
        for (let q = 0; q <= m; q++) {
          const x = Math.min(Math.max((length * q) / m, g.post.section.h / 2000), length - g.post.section.h / 2000);
          parts.push(prism(`Panou ${i + 1} · traversă`, "Traverse", g.post, at(f, x, y, jh), at(f, x, y, thick - th), f.ux));
          hardware.push(fastenerHw(g.fastener, 2 * g.count, "traversele panourilor"));
        }
      }
    });

  } else {
    rows.forEach((y, i) => parts.push(prism(`Grindă ${i + 1}`, "Grinzi de planșeu", fl.joist, at(f, 0, y, jh / 2), at(f, length, y, jh / 2), UP)));
  }
  if (fl.deck) {
    panels.push({ name: `OSB/3 ${fl.deck.t} mm`, area: length * width });
    hardware.push(fastenerHw(fl.deck.fastener, rows.length * fl.deck.rows * (Math.floor((length * 1000) / fl.deck.spacing) + 1), "podina"));
    if (fl.deck.spacing_max) notes.push("prinderile podinei sunt numărate la pasul de la reazeme, pe toată lungimea");
  }

  return { parts, panels, hardware, notes };
}
