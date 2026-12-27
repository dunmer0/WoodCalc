// Detaliul de execuție al căpriorului așezat pe pană: crestătura cu adâncimea, rezemarea și obrazul
// ei, șurubul la locul și la înclinarea lui, cu lungimile din fiecare piesă, și plăcuțele-ancoră.
import { analyzeSeat, seatShape, type SeatState } from "../joints/seat";
import { rad } from "../util";
import { fastenerHw } from "./hardware";
import { detail, extent, Items, n0 as exact, TALL } from "./pen";

/** Cotele de șantier, la milimetru */
const n0 = (x: number) => exact(Math.round(x));
import type { Detail, P2 } from "./types";

export async function seatDetail(title: string, st: SeatState, places = ""): Promise<Detail | null> {
  const s = st.spec, g = (await analyzeSeat({ ...st, forces: [], others: [], direct: [] }, [])).geometry;
  const a = rad(s.slope_deg), B = s.purlin.b / 2, H = s.purlin.h, toe = B - g.seat;
  const L = Math.max(s.purlin.b, s.rafter.h) * 1.7;
  const sh = seatShape(s, g, L), ridge = s.position === "ridge";
  const [rafter, purlin] = st.names ?? ["Căprior", "Pană"];
  return detail(title, (p) => {
    const k = p.s, it = new Items();
    const nP = it.add(purlin, `${n0(s.purlin.b)}×${n0(s.purlin.h)} ${s.purlin.material}`, 1);
    const nR = it.add(rafter, `${n0(s.rafter.b)}×${n0(s.rafter.h)} ${s.rafter.material}, crestat ${n0(g.depth)} mm`, ridge ? 2 : 1);
    const nS = it.add(fastenerHw(s.fastener, 1, "").name, s.fastener.predrilled ? "cu gaură pregătită" : "", s.count * (ridge ? 2 : 1));
    const nA = s.anchor ? it.add(`Plăcuță-ancoră pană-căprior ${s.anchor.model}`, `${s.anchor.nails} cuie cu profil Ø4×40 fiecare`, 2) : 0;

    // pana, secționată
    p.poly(sh.purlin, "lemn");
    p.hatch(sh.purlin);
    // căpriorul: muchiile de la capetele îndepărtate sunt rupturi
    const far = (q: P2) => Math.abs(Math.abs(q[0]) - L) < 0.01;
    const breaks = sh.rafter.map((q, i) => (far(q) && far(sh.rafter[(i + 1) % sh.rafter.length]) && Math.abs(q[0] - sh.rafter[(i + 1) % sh.rafter.length][0]) < 0.01 ? i : -1)).filter((i) => i >= 0);
    p.piece(sh.rafter, breaks);
    // perechea de la coamă, în oglindă
    if (ridge) p.piece(sh.rafter.map(([u, z]): P2 => [-u, z]).reverse(), breaks.map((i) => sh.rafter.length - 2 - i).map((i) => (i + sh.rafter.length) % sh.rafter.length), "ascuns");

    // șurubul, cu capul și axa lui
    const d = s.fastener.d, ax: P2 = [sh.tip[0] - sh.head[0], sh.tip[1] - sh.head[1]], len = Math.hypot(ax[0], ax[1]) || 1, u: P2 = [ax[0] / len, ax[1] / len], n: P2 = [-u[1], u[0]];
    const off = (q: P2, t: number): P2 => [q[0] + n[0] * t, q[1] + n[1] * t];
    p.poly([off(sh.head, d / 2), off(sh.tip, d / 2), off(sh.tip, -d / 2), off(sh.head, -d / 2)], "metal");
    const hd = (s.fastener.head_d ?? 2 * d) / 2;
    p.line(off(sh.head, hd), off(sh.head, -hd), "metal");
    p.line([sh.head[0] - u[0] * 8 * k, sh.head[1] - u[1] * 8 * k], [sh.tip[0] + u[0] * 6 * k, sh.tip[1] + u[1] * 6 * k], "axe");

    // plăcuța-ancoră: pe fața penei și, răsucită, pe fața căpriorului
    if (s.anchor) {
      const h = s.anchor.length / 2;
      p.poly([[-B, -h], [-B, 0], [-B - 36, h * 0.3], [-B - 36, h], [-B - 2, h], [-B - 2, -h]], "metal");
    }

    // cotele crestăturii: rezemarea, obrazul și adâncimea pe perpendiculara căpriorului
    const cheek = sh.under(B);
    if (g.seat > 1) p.adim([toe, 0], [B, 0], -H / k - 13, `rezemare ${n0(g.seat)}`);
    if (cheek < -1) p.adim([B, cheek], [B, 0], -8, n0(-cheek));
    if (g.depth > 0.5) {
      // de la colțul crestăturii, perpendicular pe intradosul căpriorului
      const foot: P2 = [B + g.depth * Math.sin(a), -g.depth * Math.cos(a)];
      p.line([B, 0], foot, "cote");
      p.text([foot[0] + 1.5 * k, foot[1] - 3 * k], `crestătură ${n0(g.depth)}`, 0, 0, "cote", 2.2);
    }
    // pana și căpriorul
    p.adim([-B, -H], [B, -H], -6);
    p.adim([-B, -H], [-B, 0], 6 + (s.anchor ? 9 : 0));
    const ur = -L + 30 * k, r0: P2 = [ur, sh.under(ur)];
    p.adim(r0, [r0[0] + s.rafter.h * Math.sin(a), r0[1] + s.rafter.h * Math.cos(a)], 0);
    // panta
    const c: P2 = [-L * 0.55, sh.top(-L * 0.55)], R = 16 * k;
    p.line(c, [c[0] + R * 1.3, c[1]], "cote");
    p.path(Array.from({ length: 9 }, (_, i): P2 => [c[0] + R * Math.cos((-a * i) / 8), c[1] + R * Math.sin((-a * i) / 8)]), "cote");
    p.text([c[0] + R * 1.35, c[1] - 3.5 * k], `${n0(s.slope_deg)}°`, 0, 0, "cote", 2.2);
    // șurubul: de la axa penei și lungimile în cele două piese
    const cross: P2 = [s.screw_u, 0];
    if (Math.abs(s.screw_u) > 0.5) p.adim([0, 0], cross, H / k + 0, undefined);
    const side = 18;
    const q0 = off(sh.head, 0), q1: P2 = [sh.head[0] + u[0] * g.l_rafter, sh.head[1] + u[1] * g.l_rafter];
    p.adim(q1, q0, -side, n0(g.l_rafter));
    p.adim(sh.tip, q1, -side, n0(g.l_purlin));
    if (Math.abs(s.tilt_deg) > 0.5) p.text([sh.head[0] + 3 * k, sh.head[1] + 3 * k], `înclinat ${n0(s.tilt_deg)}° față de verticală`, 0, 0, "cote", 2.2);
    p.line([0, 6 * k], [0, -H - 4 * k], "axe");

    // pozițiile
    p.balloon([-B * 0.4, -H * 0.72], [-B - 22 * k, -H * 0.8], nP);
    const ub = L - 26 * k, zb = (sh.top(ub) + sh.under(ub)) / 2;
    if (s.position !== "top" && !ridge) p.balloon([ub, zb], [ub + 4 * k, sh.top(ub) + 12 * k], nR);
    else p.balloon([-ub, (sh.top(-ub) + sh.under(-ub)) / 2], [-ub - 4 * k, sh.top(-ub) + 12 * k], nR);
    const mid: P2 = [sh.head[0] + u[0] * g.l_rafter * 0.5, sh.head[1] + u[1] * g.l_rafter * 0.5];
    p.balloon(mid, [mid[0] - 30 * k, mid[1] + 26 * k], nS);
    if (nA) p.balloon([-B - 20, s.anchor!.length * 0.35], [-B - 28 * k, s.anchor!.length * 0.5 + 10 * k], nA);

    const [lo] = extent(p.e), right = lo[0], top = lo[1] - 9 * k;
    const th = it.draw(p, [right, top]);
    const notes = [
      s.count > 1 ? `${s.count} șuruburi pe lățimea căpriorului, la ${n0(s.a2)} mm între ele.` : "Șurubul în axa căpriorului.",
      `Șurubul intră ${n0(g.l_rafter)} mm în căprior și ${n0(g.l_purlin)} mm în pană.`,
      ...(s.anchor ? ["Plăcuțele-ancoră: câte una pe fiecare parte a căpriorului."] : []),
      ...(places ? [places] : []),
    ];
    notes.forEach((t, i) => p.text([right, top - th - (5 + 4.5 * i) * k], t, 0, 0, "texte", 2.2));
  }, undefined, TALL);
}
