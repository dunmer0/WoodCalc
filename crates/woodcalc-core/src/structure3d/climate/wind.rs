//! Vântul pe structură: zonele de pe pereți și acoperiș (CR 1-1-4), copertinele, frecarea și
//! ipotezele de încărcare pe direcții.

use crate::structure3d::overhang::{self as overhang, OverhangInfo};
use crate::structure3d::{
    bars_in_surface, Cell, DrawnLoad, Structure3dInput, SurfaceLoad, Tributary, BINS,
};
use wc_actions::{Action, ActionKind};
use wc_common::geom::{add3, dot, dot3, norm3, scale3, sub3, V3};
use wc_frame3d::{BarLoad, Dir, LoadCase};
use wc_loads::canopy::{canopy_cf, canopy_cp, CanopyRoof, CanopyZone, CANOPY_MAX_SLOPE};
use wc_loads::wall_wind::{soffit_used, wall_cpe, WallZone};
use wc_loads::wind::{table_cpe, CpeTable, RoofZone, TableZone, WindSite};

use super::*;

/// Semnul valorilor cpe pe o față: F, G, H (apa din vânt) și I, J (apa de sub vânt) pot avea și
/// valori pozitive, care se iau separat (Tabel 4.4a, nota 1).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Front,
    Rear,
    Fixed,
}

/// Zona unui punct pentru o direcție a vântului: tabelul, zona, partea; la pereți zona A–E.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Spot {
    Roof(CpeTable, TableZone, Part),
    Wall(WallZone),
}

pub(super) struct Around {
    /// distanța de la marginea din vânt a feței (în lungul vântului)
    s: f64,
    /// distanța de la marginea din vânt a construcției
    sb: f64,
    /// distanța minimă până la capetele feței, perpendicular pe vânt
    t: f64,
    /// … și până la capetele construcției
    tb: f64,
    /// distanțele până la marginea de jos / de sus a feței, pe pantă (doar la vânt în lungul streșinii)
    low: f64,
    high: f64,
}

/// Zona peretelui cu cosinusul `c` între normala exterioară și vânt, la distanța `sb` de marginea
/// din vânt a construcției (Fig. 4.5).
fn wall_zone(c: f64, sb: f64, e: f64) -> WallZone {
    if c < -0.7 {
        WallZone::D
    } else if c > 0.7 {
        WallZone::E
    } else if sb < e / 5.0 {
        WallZone::A
    } else if sb < e {
        WallZone::B
    } else {
        WallZone::C
    }
}

fn spot(f: &Face, kind: RoofType, w: P, e: f64, upstream: bool, a: &Around) -> Spot {
    use CpeTable as T;
    use RoofZone::*;
    let r = |t, z, p| Spot::Roof(t, TableZone::of(z), p);
    let c = dot(f.down, w);
    if f.wall {
        return Spot::Wall(wall_zone(c, a.sb, e));
    }
    let fgh = |t: CpeTable, p: Part| {
        let z = if a.s < e / 10.0 {
            if a.t < e / 4.0 {
                F
            } else {
                G
            }
        } else {
            H
        };
        r(t, z, p)
    };
    if f.slope < 5.0 {
        return if a.sb < e / 10.0 {
            r(T::Flat, if a.tb < e / 4.0 { F } else { G }, Part::Fixed)
        } else if a.sb < e / 2.0 {
            r(T::Flat, H, Part::Fixed)
        } else {
            r(T::Flat, I, Part::Rear)
        };
    }
    let (windward, leeward) = (c < -0.7, c > 0.7);
    // vânt în lungul streșinii: F la streașină, G, H până la e/2, I
    let along = |t: CpeTable, eave: f64| {
        if a.s < e / 10.0 {
            r(t, if eave < e / 4.0 { F } else { G }, Part::Fixed)
        } else {
            r(t, if a.s < e / 2.0 { H } else { I }, Part::Fixed)
        }
    };
    match kind {
        RoofType::Flat => r(T::Flat, H, Part::Fixed),
        RoofType::Mono if windward => fgh(T::Mono0, Part::Front),
        RoofType::Mono if leeward => fgh(T::Mono180, Part::Fixed),
        RoofType::Mono => {
            if a.s < e / 10.0 && a.high < e / 4.0 && a.high <= a.low {
                Spot::Roof(T::Mono90, TableZone::FUp, Part::Fixed)
            } else {
                along(T::Mono90, a.low)
            }
        }
        RoofType::Duo if windward => fgh(T::Duo0, Part::Front),
        RoofType::Duo if leeward => r(T::Duo0, if a.s < e / 10.0 { J } else { I }, Part::Rear),
        RoofType::Duo => along(T::Duo90, a.low),
        RoofType::Trough if windward || leeward => {
            if upstream {
                fgh(T::Trough0, Part::Front)
            } else {
                r(T::Trough0, if a.s < e / 10.0 { J } else { I }, Part::Rear)
            }
        }
        RoofType::Trough => along(T::Trough90, a.high),
        RoofType::Hipped if windward => fgh(T::Hipped, Part::Front),
        RoofType::Hipped if leeward => {
            let z = if a.t < e / 10.0 || (!f.ridge && a.s < e / 10.0) {
                J
            } else if a.s < e / 10.0 {
                K
            } else {
                I
            };
            r(T::Hipped, z, Part::Fixed)
        }
        RoofType::Hipped => {
            let z = if a.s < e / 10.0 {
                L
            } else if f.ridge && a.sb > e / 2.0 {
                N
            } else {
                M
            };
            r(T::Hipped, z, Part::Fixed)
        }
    }
}

/// Aria pe (purtătoare, interval, zonă), pentru o față și o direcție.
pub(super) struct Bucket<Z> {
    k: usize,
    bin: usize,
    zone: Z,
    a: f64,
}

fn bucketize<Z: Copy + PartialEq>(
    tr: &Tributary,
    mut zone: impl FnMut(&Cell) -> Z,
) -> Vec<Bucket<Z>> {
    bucketize_part(tr, |c| Some((zone(c), 1.0)))
}

/// La fel, dar numai cu partea dată din fiecare celulă.
fn bucketize_part<Z: Copy + PartialEq>(
    tr: &Tributary,
    mut zone: impl FnMut(&Cell) -> Option<(Z, f64)>,
) -> Vec<Bucket<Z>> {
    let mut slots: Vec<Vec<(Z, f64)>> = vec![Vec::new(); tr.carriers.len() * BINS];
    for c in &tr.cells {
        let Some((z, part)) = zone(c) else { continue };
        let s = &mut slots[c.k * BINS + c.bin];
        // vântul nu apasă pe golurile fără fereastră
        let a = c.a * part * (1.0 - c.open[1]);
        match s.iter_mut().find(|x| x.0 == z) {
            Some(x) => x.1 += a,
            None => s.push((z, a)),
        }
    }
    slots
        .into_iter()
        .enumerate()
        .flat_map(|(q, v)| {
            v.into_iter().map(move |(zone, a)| Bucket {
                k: q / BINS,
                bin: q % BINS,
                zone,
                a,
            })
        })
        .collect()
}

/// Un caz de vânt în lucru: forțele pe (față, purtătoare, interval) se adună, apoi devin încărcări.
pub(super) struct Builder<'a> {
    faces: &'a [Face<'a>],
    f: Vec<Vec<V3>>,
}

impl<'a> Builder<'a> {
    pub(super) fn new(faces: &'a [Face<'a>]) -> Self {
        Self {
            f: faces
                .iter()
                .map(|f| vec![[0.0; 3]; f.tr.carriers.len() * BINS])
                .collect(),
            faces,
        }
    }
    pub(super) fn add(&mut self, face: usize, k: usize, bin: usize, force: V3) {
        let s = &mut self.f[face][k * BINS + bin];
        *s = add3(*s, force);
    }
    pub(super) fn is_zero(&self) -> bool {
        self.f
            .iter()
            .flatten()
            .all(|v| v.iter().all(|x| x.abs() < 1e-12))
    }
    pub(super) fn finish(self) -> (LoadCase, Vec<DrawnLoad>) {
        let mut case = LoadCase::default();
        let mut drawn = Vec::new();
        for (f, v) in self.faces.iter().zip(&self.f) {
            for (q, t) in v.iter().enumerate() {
                if norm3(*t) > 1e-12 {
                    f.tr.push(q / BINS, q % BINS, *t, &mut case, &mut drawn);
                }
            }
        }
        (case, drawn)
    }
}

/// Normala feței spre interior (sensul unei presiuni pozitive pe exterior).
fn inward(f: &Face) -> V3 {
    if f.wall {
        // componenta orizontală după normala exterioară aleasă
        let n = f.tr.pl.n;
        if n[0] * f.down[0] + n[1] * f.down[1] > 0.0 {
            scale3(n, -1.0)
        } else {
            n
        }
    } else {
        scale3(f.tr.pl.n, -1.0)
    }
}

/// Fețele cu vânt și liniile de perete ale structurii.
fn wind_faces<'a>(
    inp: &Structure3dInput,
    trs: &'a [(usize, Tributary)],
) -> (Vec<Face<'a>>, overhang::WallLines) {
    let mut fs = faces(inp, trs);
    let lines = overhang::WallLines::new(inp, &fs);
    fs.retain(|f| {
        inp.surfaces[f.si]
            .loads
            .iter()
            .any(|l| matches!(l.load, SurfaceLoad::Wind { .. }))
    });
    (fs, lines)
}

/// Streșinile pe care s-a pus vânt pe dedesubt (pentru afișare).
pub(crate) fn overhang_info(
    inp: &Structure3dInput,
    trs: &[(usize, Tributary)],
) -> Vec<OverhangInfo> {
    match (inp.wind_zones, inp.wind) {
        (Some(z), Some(_)) if matches!(z.kind, WindKind::Enclosed { .. }) => {
            let (fs, lines) = wind_faces(inp, trs);
            let edges = overhang::edges(inp, &fs, &lines, z.overhang, &mut Vec::new());
            overhang::info(&fs, &edges)
        }
        _ => Vec::new(),
    }
}

pub(crate) fn wind_cases(
    inp: &Structure3dInput,
    trs: &[(usize, Tributary)],
    warnings: &mut Vec<String>,
) -> Vec<Generated> {
    let (Some(zones), Some(site)) = (inp.wind_zones, wind_site(inp)) else {
        return Vec::new();
    };
    let base = wind_base(inp);
    let Some(&b0) = base.first() else {
        return Vec::new();
    };
    let (fs, lines) = wind_faces(inp, trs);
    if fs.iter().all(|f| f.tr.cells.is_empty()) {
        return Vec::new();
    }
    let (u, v) = axes(&fs);
    let dirs: [P; 4] = [u, v, neg(u), neg(v)];
    let kind = roof_type(&fs, &dirs);
    let q = site.design_qp();
    let group = inp.actions[b0]
        .exclusive_group
        .clone()
        .unwrap_or_else(|| "vânt".into());
    let action = |name: String| Action {
        name,
        kind: ActionKind::Wind,
        duration: inp.actions[b0].duration,
        exclusive_group: Some(group.clone()),
    };
    let ctx = WindCtx {
        inp,
        fs: &fs,
        dirs,
        kind,
        site,
        q,
        area: zones.area,
    };
    let list = match zones.kind {
        WindKind::Enclosed { dominant } => {
            let eaves = overhang::edges(inp, &fs, &lines, zones.overhang, warnings);
            ctx.enclosed(dominant, &eaves, warnings)
        }
        WindKind::Canopy { obstruction } => ctx.canopy(obstruction, warnings),
    };
    list.into_iter()
        .map(|(name, case, drawn)| Generated {
            action: action(name),
            base: base.clone(),
            case,
            drawn,
        })
        .collect()
}

pub(super) struct WindCtx<'a> {
    inp: &'a Structure3dInput,
    fs: &'a [Face<'a>],
    dirs: [P; 4],
    kind: RoofType,
    site: WindSite,
    /// γIw·qp [kN/m²]
    q: f64,
    area: Option<f64>,
}

pub(super) type NamedCase = (String, LoadCase, Vec<DrawnLoad>);

/// La copertine: zonele suprapuse într-un punct (biți A B C D) și, pe cele patru direcții, dacă
/// punctul e în jumătatea din vânt
pub(super) type CanopySpot = (u8, [bool; 4]);

/// cp,net pe (fața, punct)
pub(super) type CanopyCp<'a> = &'a dyn Fn(usize, &CanopySpot) -> f64;

impl WindCtx<'_> {
    fn plan(&self, f: &Face, c: &Cell) -> P {
        let p = f.tr.pl.to3(c.p);
        [p[0], p[1]]
    }

    fn enclosed(
        &self,
        dominant: Option<Side>,
        eaves: &[Vec<overhang::Edge>],
        warnings: &mut Vec<String>,
    ) -> Vec<NamedCase> {
        let h = self.site.z_e;
        let mut out = Vec::new();
        let areas: Vec<Vec<f64>> = self
            .fs
            .iter()
            .map(|f| loaded_areas(self.inp, f.tr))
            .collect();
        // distanțele până la marginile feței pe u și v (o dată pe celulă): [−u, +u, −v, +v]
        let mut buf = Vec::new();
        let runs: Vec<Vec<[f64; 4]>> = self
            .fs
            .iter()
            .map(|f| {
                f.tr.cells
                    .iter()
                    .map(|c| {
                        if f.wall {
                            return [0.0; 4];
                        }
                        let p = self.plan(f, c);
                        let a = run(self.fs, f.group, p, self.dirs[0], &mut buf);
                        let b = run(self.fs, f.group, p, self.dirs[1], &mut buf);
                        [a.0, a.1, b.0, b.1]
                    })
                    .collect()
            })
            .collect();
        for (wi, &w) in self.dirs.iter().enumerate() {
            let cross = self.dirs[(wi + 1) % 4];
            let (a0, a1) = extent(self.fs, w);
            let (c0, c1) = extent(self.fs, cross);
            let (d, b) = (a1 - a0, c1 - c0);
            let e = b.min(2.0 * h);
            // panta apei din vânt dă coeficienții la patru pante (Tabel 4.5, nota 3)
            let (sa, st) = self
                .fs
                .iter()
                .filter(|f| !f.wall && f.slope >= 5.0 && dot(f.down, w) < -0.7)
                .fold((0.0, 0.0), |x, f| {
                    (x.0 + f.tr.area * f.slope, x.1 + f.tr.area)
                });
            let alpha_w = (st > 0.0).then_some(sa / st);
            let alpha_of = |f: &Face| {
                if self.kind == RoofType::Hipped {
                    alpha_w.unwrap_or(f.slope)
                } else {
                    f.slope
                }
            };
            let mid = 0.5 * (a0 + a1);
            let buckets: Vec<Vec<Bucket<Spot>>> = self
                .fs
                .iter()
                .zip(&runs)
                .map(|(f, rn)| {
                    let upstream = dot(f.centroid, w) < mid;
                    let mut i = 0;
                    // marginea de jos a feței e spre +cross?
                    let low_plus = dot(f.down, cross) > 0.0;
                    bucketize(f.tr, |c| {
                        let r = rn[i];
                        i += 1;
                        let p = self.plan(f, c);
                        let (back, left, right) = match wi {
                            0 => (r[0], r[2], r[3]),
                            1 => (r[2], r[1], r[0]),
                            2 => (r[1], r[3], r[2]),
                            _ => (r[3], r[0], r[1]),
                        };
                        // `right` = spre +cross
                        let (low, high) = if low_plus {
                            (right, left)
                        } else {
                            (left, right)
                        };
                        let y = dot(p, cross);
                        let ar = Around {
                            s: back,
                            sb: dot(p, w) - a0,
                            t: left.min(right),
                            tb: (y - c0).min(c1 - y),
                            low,
                            high,
                        };
                        spot(f, self.kind, w, e, upstream, &ar)
                    })
                })
                .collect();
            // fața de jos a streșinilor: zona de perete de lângă ele (4.2.1(4)); la colț, unde se
            // întâlnesc doi pereți, cel cu presiunea mai mare (ridică mai mult)
            let under: Vec<Vec<Bucket<WallZone>>> = self
                .fs
                .iter()
                .enumerate()
                .map(|(fi, f)| {
                    if eaves[fi].is_empty() {
                        return Vec::new();
                    }
                    let (pl, c) = (&f.tr.pl, f.tr.cell);
                    let half = [
                        [0.5 * c[0] * pl.u[0], 0.5 * c[0] * pl.u[1]],
                        [0.5 * c[1] * pl.v[0], 0.5 * c[1] * pl.v[1]],
                    ];
                    bucketize_part(f.tr, |c| {
                        let p = self.plan(f, c);
                        overhang::cover(self.fs, fi, &eaves[fi], p, half)
                            .map(|(out, part)| (wall_zone(dot(out, w), dot(p, w) - a0, e), part))
                            .max_by(|x, y| {
                                let c = |z| wall_cpe(z, h / d.max(0.1), 10.0);
                                c(x.0).total_cmp(&c(y.0))
                            })
                    })
                })
                .collect();
            let cpe = |fi: usize, k: usize, s: Spot, front_pos: bool, rear_pos: bool| -> f64 {
                let f = &self.fs[fi];
                let area = self.area.unwrap_or(areas[fi][k]);
                match s {
                    Spot::Wall(z) => wall_cpe(z, h / d.max(0.1), area),
                    Spot::Roof(t, z, part) => {
                        let c = table_cpe(t, z, alpha_of(f), area);
                        let pos = match part {
                            Part::Front => front_pos,
                            Part::Rear => rear_pos,
                            Part::Fixed => false,
                        };
                        if pos {
                            c.cpe_pos
                        } else {
                            c.cpe_neg
                        }
                    }
                }
            };
            let differs = |part: Part| {
                buckets.iter().enumerate().any(|(fi, bs)| {
                    bs.iter().any(|b| {
                        matches!(b.zone, Spot::Roof(_, _, p) if p == part)
                            && (cpe(fi, b.k, b.zone, true, true)
                                - cpe(fi, b.k, b.zone, false, false))
                            .abs()
                                > 1e-9
                    })
                })
            };
            let (fp, rp) = (differs(Part::Front), differs(Part::Rear));
            // presiunea interioară
            let cpis: Vec<f64> = match dominant {
                Some(side) => {
                    let c = dot(side.outward(), w);
                    let z = if c < -0.7 {
                        WallZone::D
                    } else if c > 0.7 {
                        WallZone::E
                    } else {
                        WallZone::A
                    };
                    vec![0.9 * wall_cpe(z, h / d.max(0.1), 10.0)]
                }
                None if self.site.internal_pressure => vec![0.2, -0.3],
                None => vec![0.0],
            };
            let two = cpis.len() == 2;
            let mut signs = vec![(false, false)];
            if fp {
                signs.push((true, false));
            }
            if rp {
                signs.push((false, true));
            }
            if fp && rp {
                signs.push((true, true));
            }
            for (sf, sr) in signs {
                for &cpi in &cpis {
                    // cu ambele presiuni interioare, doar perechile care pot fi determinante
                    if two && (fp || rp) {
                        let skip = match (sf, sr) {
                            (false, false) => cpi < 0.0,
                            (true, false) => false,
                            _ => cpi > 0.0,
                        };
                        if skip {
                            continue;
                        }
                    }
                    // cu sucțiune interioară, sau cu presiune pe o apă, e o ipoteză de apăsare
                    let uplift = !(cpi < 0.0 || cpi == 0.0 && (sf || sr));
                    let mut bl = Builder::new(self.fs);
                    for (fi, bs) in buckets.iter().enumerate() {
                        let n = inward(&self.fs[fi]);
                        for b in bs {
                            let p = self.q * (cpe(fi, b.k, b.zone, sf, sr) - cpi);
                            bl.add(fi, b.k, b.bin, scale3(n, p * b.a));
                        }
                        for b in &under[fi] {
                            // presiunea de pe perete în locul celei interioare
                            let c = cpe(fi, b.k, Spot::Wall(b.zone), sf, sr);
                            let p = self.q * (cpi - soffit_used(c, uplift));
                            bl.add(fi, b.k, b.bin, scale3(n, p * b.a));
                        }
                    }
                    if bl.is_zero() {
                        continue;
                    }
                    let sign = |x: bool| if x { "+" } else { "−" };
                    let mut name = format!("W{}", dir_label(w));
                    if fp || rp {
                        name += &format!(" ({}/{})", sign(sf), sign(sr));
                    }
                    if two || dominant.is_some() {
                        name += &format!(" cpi {}", signed(cpi));
                    }
                    let (c, dr) = bl.finish();
                    out.push((name, c, dr));
                }
            }
        }
        if self
            .fs
            .iter()
            .any(|f| !f.wall && f.slope > 5.0 && f.slope < 75.0)
            && self.kind == RoofType::Hipped
            && self.fs.iter().filter(|f| !f.wall).count() > 4
        {
            warnings.push("Vântul: acoperișul are mai mult de patru ape sau dolii; CR 1-1-4 nu are zone pentru el, așa că fiecare apă a primit zonele de la acoperișul în patru ape (Tabel 4.5).".into());
        }
        out
    }

    fn canopy(&self, obstruction: Option<f64>, warnings: &mut Vec<String>) -> Vec<NamedCase> {
        let fs = self.fs;
        let (roof, sgn) = match self.kind {
            RoofType::Flat | RoofType::Mono => (CanopyRoof::Monopitch, 1.0),
            RoofType::Trough => (CanopyRoof::Duopitch, -1.0),
            RoofType::Duo | RoofType::Hipped => (CanopyRoof::Duopitch, 1.0),
        };
        if self.kind == RoofType::Hipped {
            warnings.push("Vântul: CR 1-1-4 4.3 nu are tabel pentru copertine cu mai mult de două ape; am folosit cp,net de la două ape (Tabel 4.7) pe fiecare apă, cu cazuri de încărcare doar pe jumătatea din vânt.".into());
        }
        if fs
            .iter()
            .any(|f| !f.wall && f.slope > CANOPY_MAX_SLOPE + 0.5)
        {
            warnings.push(format!("Vântul: tabelele pentru copertine se opresc la panta de {CANOPY_MAX_SLOPE}°; la panta mai mare am folosit valorile de la {CANOPY_MAX_SLOPE}°."));
        }
        if fs.iter().any(|f| f.wall) {
            warnings.push("Vântul: la copertine, suprafețele verticale nu primesc vânt pe zone. Dacă structura are pereți, alege „închisă”.".into());
        }
        let mut buf = Vec::new();
        // zonele fiecărei celule, ca mască de biți A B C D (la suprapuneri se ia cea mai defavorabilă)
        let masks: Vec<Vec<Bucket<CanopySpot>>> = fs
            .iter()
            .map(|f| {
                let qd = quadrant(f.down, &self.dirs);
                let (e0, e1) = extent(fs, self.dirs[qd]);
                let (g0, g1) = extent(fs, self.dirs[(qd + 1) % 4]);
                let (d, b) = (e1 - e0, g1 - g0);
                bucketize(f.tr, |c| {
                    let p = self.plan(f, c);
                    // jumătatea din vânt, pe cele patru direcții
                    let half: [bool; 4] = std::array::from_fn(|k| {
                        let (a0, a1) = extent_cached(k, (e0, e1), (g0, g1), qd);
                        dot(p, self.dirs[k]) < 0.5 * (a0 + a1)
                    });
                    if f.wall {
                        return (0, half);
                    }
                    let (up, low) = run(fs, f.group, p, f.down, &mut buf);
                    let across = [-f.down[1], f.down[0]];
                    let (l, r) = run(fs, f.group, p, across, &mut buf);
                    let edge = d / 10.0;
                    let mut m = 0u8;
                    match self.kind {
                        RoofType::Flat | RoofType::Mono => {
                            if low < edge || up < edge {
                                m |= 4;
                            }
                        }
                        RoofType::Trough => {
                            if up < edge {
                                m |= 4;
                            }
                            if low < edge {
                                m |= 8;
                            }
                        }
                        RoofType::Duo | RoofType::Hipped => {
                            if low < edge {
                                m |= 4;
                            }
                            if up < edge {
                                m |= 8;
                            }
                        }
                    }
                    if self.kind != RoofType::Hipped && l.min(r) < b / 10.0 {
                        m |= 2;
                    }
                    (if m == 0 { 1 } else { m }, half)
                })
            })
            .collect();
        let cp = |f: &Face, mask: u8, max: bool| {
            [CanopyZone::A, CanopyZone::B, CanopyZone::C, CanopyZone::D]
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, z)| {
                    let c = canopy_cp(roof, *z, sgn * f.slope, obstruction);
                    if max {
                        c.max
                    } else {
                        -c.min
                    }
                })
                .fold(0.0, f64::max)
                * if max { 1.0 } else { -1.0 }
        };
        let bare = self.bare_bars();
        let mut out = Vec::new();
        let mut emit = |name: String, k: usize, p: CanopyCp| {
            let w = self.dirs[k];
            let mut bl = Builder::new(fs);
            for (fi, bs) in masks.iter().enumerate() {
                if fs[fi].wall {
                    continue;
                }
                let n = inward(&fs[fi]);
                for b in bs {
                    // frecarea pe ambele fețe, în direcția vântului
                    let fr = 2.0 * CANOPY_FRICTION * self.q * b.a;
                    bl.add(
                        fi,
                        b.k,
                        b.bin,
                        add3(
                            scale3(n, self.q * p(fi, &b.zone) * b.a),
                            [w[0] * fr, w[1] * fr, 0.0],
                        ),
                    );
                }
            }
            let (mut case, mut drawn) = bl.finish();
            self.bar_wind(&bare, w, &mut case, &mut drawn);
            out.push((name, case, drawn));
        };
        let tag = |max: bool| if max { "apăsare" } else { "ridicare" };
        for k in 0..4 {
            let l = dir_label(self.dirs[k]);
            for max in [true, false] {
                emit(format!("W{l} {}", tag(max)), k, &|fi, z| {
                    cp(&fs[fi], z.0, max)
                });
            }
            for max in [true, false] {
                match self.kind {
                    RoofType::Mono | RoofType::Flat => {
                        // cf cu centrul de presiune la d/4: rezultanta pe jumătatea din vânt
                        let along = fs.iter().any(|f| {
                            self.kind == RoofType::Flat || dot(f.down, self.dirs[k]).abs() > 0.7
                        });
                        if along {
                            emit(format!("W{l} {}, la d/4", tag(max)), k, &|fi, z| {
                                let c = canopy_cf(roof, fs[fi].slope, obstruction);
                                if z.1[k] {
                                    2.0 * if max { c.max } else { c.min }
                                } else {
                                    0.0
                                }
                            });
                        }
                    }
                    _ => {
                        // doar apele din vânt încărcate, celelalte fără încărcare
                        let on = |f: &Face| {
                            let c = dot(f.down, self.dirs[k]) * sgn;
                            c < -0.3
                        };
                        if fs.iter().any(on) {
                            emit(format!("W{l} {}, o parte", tag(max)), k, &|fi, z| {
                                if on(&fs[fi]) {
                                    cp(&fs[fi], z.0, max)
                                } else {
                                    0.0
                                }
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// Barele care nu stau în planul unei suprafețe cu vânt (stâlpi, grinzi, contrafișe…).
    fn bare_bars(&self) -> Vec<usize> {
        let mut covered = vec![false; self.inp.bars.len()];
        for f in self.fs {
            for k in bars_in_surface(self.inp, &f.tr.pl, &f.tr.poly) {
                covered[k] = true;
            }
            for &k in &f.tr.carriers {
                covered[k] = true;
            }
        }
        (0..covered.len()).filter(|&k| !covered[k]).collect()
    }

    /// Vântul pe barele descoperite: q = cf·γIw·qp·(lățimea văzută din vânt), cu componenta vântului
    /// perpendiculară pe bară; fără adăpostirea dintre bare.
    fn bar_wind(&self, bars: &[usize], w: P, case: &mut LoadCase, drawn: &mut Vec<DrawnLoad>) {
        let w3 = [w[0], w[1], 0.0];
        for &k in bars {
            let b = &self.inp.bars[k];
            let (pi, pj) = (self.inp.nodes[b.i].v(), self.inp.nodes[b.j].v());
            let l = norm3(sub3(pj, pi));
            let Some(g) = self.inp.sections.get(b.section) else {
                continue;
            };
            let r = wc_frame3d::axes(pi, pj, b.roll_deg);
            let perp = sub3(w3, scale3(r[0], dot3(w3, r[0])));
            let s = norm3(perp);
            if s < 1e-3 || l < 1e-6 {
                continue;
            }
            let n = scale3(perp, 1.0 / s);
            let sec = g.design().section;
            let (bw, bh) = (
                g.overall_b() / 1000.0,
                wc_common::units::in_mm(sec.h) / 1000.0,
            );
            let width = bw * dot3(n, r[2]).abs() + bh * dot3(n, r[1]).abs();
            let q = scale3(n, BAR_CF * self.q * s * s * width);
            for (c, dir) in [(0usize, Dir::X), (1, Dir::Y), (2, Dir::Z)] {
                if q[c].abs() > 1e-9 {
                    case.bar_loads.push(BarLoad {
                        bar: k,
                        q1: q[c],
                        q2: q[c],
                        a: 0.0,
                        b: None,
                        dir,
                        projected: false,
                    });
                }
            }
            drawn.push(DrawnLoad {
                bar: k,
                a: 0.0,
                b: l,
                q,
            });
        }
    }
}

/// Întinderea pe direcția `k` din cele calculate pe direcția `qd` a feței și pe perpendiculara ei.
fn extent_cached(k: usize, along: (f64, f64), across: (f64, f64), qd: usize) -> (f64, f64) {
    match (k + 4 - qd) % 4 {
        0 => along,
        1 => across,
        2 => (-along.1, -along.0),
        _ => (-across.1, -across.0),
    }
}

fn signed(x: f64) -> String {
    let s = format!("{:.2}", x.abs()).replace('.', ",");
    let s = s.trim_end_matches('0').trim_end_matches(',');
    format!("{}{s}", if x < 0.0 { "−" } else { "+" })
}
