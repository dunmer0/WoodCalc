//! Alte șabloane de structuri spațiale: terasă, carport cu o apă și mansardă cu pante frânte.
//!
//! Alegerile de modelare, comune cu `structure3d_templates`:
//! - stâlpii sunt articulați la bază, căpriorii, grinzile de planșeu și contrafișele la capete;
//! - unde peste stâlp trece o grindă sau un căprior continuu, capul stâlpului e articulat, ca
//!   momentul din grindă să nu intre în stâlp;
//! - latura lipită de casă e un șir de reazeme fixe pe perete, câte unul de fiecare grindă sau
//!   căprior (papuci pe talpa prinsă de perete).

use serde::{Deserialize, Serialize};
use wc_ec5::sls::DeflectionCategory;
use wc_frame3d::Support;

use crate::structure3d::templates::{
    group, roof_loads, sorted_unique, Builder, TemplateActions, TemplateModel,
};
use crate::structure3d::{Surface, SurfaceLoad, ZonedLoad};

/// Terasă pe stâlpi: șiruri de grinzi pe X, grinzi secundare pe Y, contrafișe la stâlpi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerraceParams {
    /// Lungimea, pe X (în lungul casei) [m]
    pub length: f64,
    /// Lățimea, pe Y [m]
    pub width: f64,
    /// Cota axelor grinzilor față de reazemul stâlpilor [m]
    pub height: f64,
    /// Distanța maximă dintre stâlpi, pe X [m]
    pub post_spacing: f64,
    /// Distanța maximă dintre șirurile de grinzi principale, pe Y [m]
    pub beam_spacing: f64,
    /// Interaxul grinzilor secundare [m]
    pub joist_spacing: f64,
    /// Contrafișa, pe fiecare latură [m]
    pub brace: f64,
    /// Pardoseala [kN/m²]
    pub dead: f64,
    /// Încărcarea utilă [kN/m²]
    pub live: f64,
    /// Latura din spate (y = lățimea) se prinde de peretele casei
    pub on_wall: bool,
    #[serde(default)]
    pub actions: TemplateActions,
}

/// Carport cu o apă: două șiruri de stâlpi cu grinzi continue și căpriori cu streșini.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CarportParams {
    /// Lungimea, pe X [m]
    pub length: f64,
    /// Distanța dintre șirurile de stâlpi, pe Y [m]
    pub width: f64,
    /// Înălțimea la șirul de jos (y = 0) [m]
    pub height: f64,
    pub slope_deg: f64,
    /// Streașina de jos și cea de sus, pe orizontală [m]
    pub overhang_low: f64,
    pub overhang_high: f64,
    pub post_spacing: f64,
    pub rafter_spacing: f64,
    pub brace: f64,
    /// Învelitoarea [kN/m²]
    pub roof_dead: f64,
    /// Latura de sus se prinde de peretele casei (fără stâlpi și fără streașină acolo)
    pub on_wall: bool,
    #[serde(default)]
    pub actions: TemplateActions,
}

/// Mansardă cu pante frânte, cu coama pe X.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MansardParams {
    pub length: f64,
    /// Deschiderea între picioarele căpriorilor, pe Y [m]
    pub span: f64,
    /// Înălțimea frângerii (a panelor și a cleștilor) [m]
    pub break_height: f64,
    /// Panta de jos și panta de sus [°]
    pub lower_slope_deg: f64,
    pub upper_slope_deg: f64,
    pub rafter_spacing: f64,
    /// Distanța maximă dintre stâlpii de sub pane [m]
    pub frame_spacing: f64,
    pub brace: f64,
    pub roof_dead: f64,
    /// Tavanul, pe clești [kN/m²]
    pub ceiling_dead: f64,
    #[serde(default)]
    pub actions: TemplateActions,
}

/// Sucțiunea pe fețele de sub vânt când vântul apasă fața din față (valoare orientativă).
const LEEWARD_SUCTION: f64 = 0.5;

/// Interaxul șipcilor care țin lateral căpriorii [m].
const BATTENS: f64 = 0.4;

const ROOF: Option<DeflectionCategory> = Some(DeflectionCategory::RaftersAndPurlins);

/// Pozițiile unui șir cu pasul cel mult `step`, de la 0 la `l`.
fn even(l: f64, step: f64, min_step: f64) -> Vec<f64> {
    let n = (l / step.max(min_step) - 1e-6).ceil().max(1.0) as usize;
    (0..=n).map(|k| l * k as f64 / n as f64).collect()
}

fn positive(what: &str, values: &[f64]) -> Result<(), String> {
    if values.iter().all(|v| v.is_finite() && *v > 0.4) {
        Ok(())
    } else {
        Err(format!("dimensiunile sunt prea mici pentru {what}"))
    }
}

/// Contrafișa posibilă: cel mult 45% din stâlp și din câmpurile dintre reazeme.
fn brace_size(brace: f64, limits: &[f64]) -> Result<f64, String> {
    let br = limits.iter().fold(brace, |b, l| b.min(l * 0.45));
    if br < 0.15 {
        return Err(
            "fără contrafișe structura nu are stabilitate laterală; dă cel puțin 0,15 m".into(),
        );
    }
    Ok(br)
}

struct Frame {
    b: Builder,
    supports: Vec<Support>,
    braces: Vec<(usize, usize)>,
}

impl Frame {
    fn new() -> Self {
        Self {
            b: Builder {
                nodes: Vec::new(),
                bars: Vec::new(),
            },
            supports: Vec::new(),
            braces: Vec::new(),
        }
    }

    /// Stâlp articulat la bază și la cap, cu nodul contrafișelor la `br` sub cap.
    fn post(&mut self, name: &str, (x, y, z): (f64, f64, f64), br: f64) -> usize {
        let base = self.b.node(x, y, 0.0);
        let knee = self.b.node(x, y, z - br);
        let top = self.b.node(x, y, z);
        self.supports.push(Support::pinned(base));
        self.b.chain(name, &[base, knee, top], 0, false);
        self.b.bars.last_mut().expect("stâlpul").hinge_j = true;
        knee
    }

    /// Grinda continuă de pe un șir de stâlpi (la `y`, cota `z`), cu noduri în dreptul
    /// căpriorilor `raf_x` și la capetele contrafișelor `bx`, plus contrafișele din lungul ei.
    fn braced_beam(
        &mut self,
        name: &str,
        raf_x: &[f64],
        bx: &[(f64, f64)],
        (y, z): (f64, f64),
        br: f64,
        l: f64,
    ) {
        let xs = sorted_unique(
            raf_x
                .iter()
                .copied()
                .chain(bx.iter().map(|b| b.1))
                .collect(),
            0.0,
            l,
        );
        let ids: Vec<usize> = xs.iter().map(|&x| self.b.node(x, y, z)).collect();
        self.b.chain(name, &ids, 1, false);
        for &(x, xx) in bx {
            let (a, c) = (self.b.node(x, y, z - br), self.b.node(xx, y, z));
            self.braces.push((a, c));
        }
    }

    fn done(
        mut self,
        section: usize,
        sections: Vec<crate::structure3d::SectionGroup>,
        surfaces: Vec<Surface>,
    ) -> TemplateModel {
        for (k, (i, j)) in std::mem::take(&mut self.braces).into_iter().enumerate() {
            self.b
                .bar(format!("Contrafișă {}", k + 1), i, j, section, true, true);
        }
        TemplateModel {
            nodes: self.b.nodes,
            bars: self.b.bars,
            sections,
            supports: self.supports,
            surfaces,
            warnings: Vec::new(),
        }
    }
}

fn surface(name: &str, nodes: Vec<usize>, loads: Vec<ZonedLoad>) -> Surface {
    Surface {
        name: name.into(),
        nodes,
        carriers: None,
        loads,
        openings: Vec::new(),
        bracing: None,
    }
}

/// Abscisele de la stâlpi unde ajung contrafișele, pe un șir de lungime `l`.
fn brace_xs(posts: &[f64], br: f64, l: f64) -> Vec<(f64, f64)> {
    posts
        .iter()
        .flat_map(|&x| [(x, x - br), (x, x + br)])
        .filter(|&(_, xx)| xx > -1e-9 && xx < l + 1e-9)
        .collect()
}

pub fn terrace(p: &TerraceParams) -> Result<TemplateModel, String> {
    let (l, w, h) = (p.length, p.width, p.height);
    positive("o terasă", &[l, w, h])?;
    let post_x = even(l, p.post_spacing, 0.5);
    let beam_y = even(w, p.beam_spacing, 0.5);
    let br = brace_size(p.brace, &[h, post_x[1], beam_y[1]])?;
    let joist_x = sorted_unique(
        even(l, p.joist_spacing, 0.2)
            .into_iter()
            .chain(post_x.iter().copied())
            .collect(),
        0.0,
        l,
    );
    let rows: Vec<f64> = beam_y
        .iter()
        .copied()
        .filter(|&y| !(p.on_wall && y > w - 1e-6))
        .collect();
    let floor = Some(DeflectionCategory::FloorTimberFinish);
    let sections = vec![
        group("Stâlpi", 140.0, 140.0, None),
        group("Grinzi principale", 120.0, 200.0, floor),
        group("Grinzi secundare", 80.0, 180.0, floor),
        group("Contrafișe", 80.0, 100.0, None),
    ];
    let mut f = Frame::new();
    let bx = brace_xs(&post_x, br, l);
    for (r, &y) in rows.iter().enumerate() {
        let letter = (b'A' + (r % 26) as u8) as char;
        for (k, &x) in post_x.iter().enumerate() {
            let knee = f.post(&format!("Stâlp {letter}{}", k + 1), (x, y, h), br);
            // contrafișele pe Y, în grinda secundară din dreptul stâlpului
            for yy in [y - br, y + br] {
                if yy > -1e-9 && yy < w + 1e-9 {
                    let n = f.b.node(x, yy, h);
                    f.braces.push((knee, n));
                }
            }
        }
        let xs = sorted_unique(
            joist_x
                .iter()
                .copied()
                .chain(bx.iter().map(|b| b.1))
                .collect(),
            0.0,
            l,
        );
        let ids: Vec<usize> = xs.iter().map(|&x| f.b.node(x, y, h)).collect();
        f.b.chain(&format!("Grindă principală {letter}"), &ids, 1, false);
        for &(x, xx) in &bx {
            let (a, c) = (f.b.node(x, y, h - br), f.b.node(xx, y, h));
            f.braces.push((a, c));
        }
    }
    for (k, &x) in joist_x.iter().enumerate() {
        let mut ys = beam_y.clone();
        if post_x.iter().any(|px| (px - x).abs() < 1e-3) {
            ys.extend(rows.iter().flat_map(|y| [y - br, y + br]));
        }
        let ids: Vec<usize> = sorted_unique(ys, 0.0, w)
            .iter()
            .map(|&y| f.b.node(x, y, h))
            .collect();
        let first = f.b.bars.len();
        f.b.chain(&format!("Grindă secundară {}", k + 1), &ids, 2, true);
        for bar in &mut f.b.bars[first..] {
            // pardoseala ține marginea comprimată
            bar.ltb_braced = true;
            bar.restraint_z = Some(0.0);
        }
        if p.on_wall {
            f.supports
                .push(Support::pinned(*ids.last().expect("capătul de la perete")));
        }
    }
    let mut loads = Vec::new();
    for (action, value) in [(p.actions.dead, p.dead), (p.actions.imposed, p.live)] {
        if let Some(action) = action.filter(|_| value > 0.0) {
            loads.push(
                SurfaceLoad::Area {
                    action,
                    value,
                    projected: false,
                }
                .into(),
            );
        }
    }
    if let Some(action) = p.actions.snow {
        loads.push(
            SurfaceLoad::Snow {
                action,
                factor: 1.0,
            }
            .into(),
        );
    }
    let nodes = vec![
        f.b.node(0.0, 0.0, h),
        f.b.node(l, 0.0, h),
        f.b.node(l, w, h),
        f.b.node(0.0, w, h),
    ];
    Ok(f.done(3, sections, vec![surface("Pardoseală", nodes, loads)]))
}

pub fn carport(p: &CarportParams) -> Result<TemplateModel, String> {
    let (l, w, h) = (p.length, p.width, p.height);
    positive("un carport", &[l, w, h])?;
    if !(0.0..=45.0).contains(&p.slope_deg) {
        return Err("panta carportului trebuie să fie între 0° și 45°".into());
    }
    let tan = p.slope_deg.to_radians().tan();
    let z = |y: f64| h + y * tan;
    let post_x = even(l, p.post_spacing, 0.5);
    let br = brace_size(p.brace, &[h, post_x[1], w])?;
    let raf_x = sorted_unique(
        even(l, p.rafter_spacing, 0.2)
            .into_iter()
            .chain(post_x.iter().copied())
            .collect(),
        0.0,
        l,
    );
    let low = -p.overhang_low.max(0.0);
    let high = w + if p.on_wall {
        0.0
    } else {
        p.overhang_high.max(0.0)
    };
    if z(low) < 0.5 {
        return Err("streașina de jos ajunge prea aproape de pământ".into());
    }
    let rows: &[f64] = if p.on_wall { &[0.0] } else { &[0.0, w] };
    let sections = vec![
        group("Stâlpi", 140.0, 140.0, None),
        group("Grinzi", 120.0, 200.0, ROOF),
        // cât să încapă două șuruburi pe lățime în reazemul pe grindă
        group("Căpriori", 120.0, 180.0, ROOF),
        group("Contrafișe", 80.0, 100.0, None),
    ];
    let mut f = Frame::new();
    let bx = brace_xs(&post_x, br, l);
    for (r, &y) in rows.iter().enumerate() {
        let letter = ["A", "B"][r];
        for (k, &x) in post_x.iter().enumerate() {
            let knee = f.post(&format!("Stâlp {letter}{}", k + 1), (x, y, z(y)), br);
            // contrafișa transversală, în căpriorul din dreptul stâlpului, spre interior
            let yy = if r == 0 { y + br } else { y - br };
            let n = f.b.node(x, yy, z(yy));
            f.braces.push((knee, n));
        }
        f.braced_beam(&format!("Grindă {letter}"), &raf_x, &bx, (y, z(y)), br, l);
    }
    for (k, &x) in raf_x.iter().enumerate() {
        let mut ys = vec![low, 0.0, w, high];
        if post_x.iter().any(|px| (px - x).abs() < 1e-3) {
            ys.push(br);
            if !p.on_wall {
                ys.push(w - br);
            }
        }
        let ids: Vec<usize> = sorted_unique(ys, low, high)
            .iter()
            .map(|&y| f.b.node(x, y, z(y)))
            .collect();
        let first = f.b.bars.len();
        f.b.chain(&format!("Căprior {}", k + 1), &ids, 2, false);
        for bar in &mut f.b.bars[first..] {
            bar.restraint_z = Some(BATTENS);
        }
        if p.on_wall {
            f.b.bars.last_mut().expect("căpriorul").hinge_j = true;
            f.supports
                .push(Support::pinned(*ids.last().expect("capătul de la perete")));
        }
    }
    let nodes = vec![
        f.b.node(0.0, low, z(low)),
        f.b.node(l, low, z(low)),
        f.b.node(l, high, z(high)),
        f.b.node(0.0, high, z(high)),
    ];
    let loads = roof_loads(&p.actions, p.roof_dead);
    Ok(f.done(3, sections, vec![surface("Acoperiș", nodes, loads)]))
}

pub fn mansard(p: &MansardParams) -> Result<TemplateModel, String> {
    let (l, w, hb) = (p.length, p.span, p.break_height);
    positive("o mansardă", &[l, w, hb])?;
    let slope = |s: f64| (5.0..=88.0).contains(&s);
    if !(slope(p.lower_slope_deg)
        && slope(p.upper_slope_deg)
        && p.lower_slope_deg > p.upper_slope_deg)
    {
        return Err("panta de jos trebuie să fie mai mare decât panta de sus".into());
    }
    let yb = hb / p.lower_slope_deg.to_radians().tan();
    if yb > w / 2.0 - 0.5 {
        return Err(format!(
            "frângerea iese prea aproape de coamă: la panta de jos și înălțimea date, e la {yb:.2} m de streașină"
        ));
    }
    let hr = hb + (w / 2.0 - yb) * p.upper_slope_deg.to_radians().tan();
    let frames = even(l, p.frame_spacing, 0.5);
    let br = brace_size(p.brace, &[hb, frames[1]])?;
    let raf_x = sorted_unique(
        even(l, p.rafter_spacing, 0.2)
            .into_iter()
            .chain(frames.iter().copied())
            .collect(),
        0.0,
        l,
    );
    let sections = vec![
        group("Stâlpi", 140.0, 140.0, None),
        group("Pane la frângere", 140.0, 200.0, ROOF),
        group("Căpriori de jos", 80.0, 160.0, ROOF),
        group("Căpriori de sus", 80.0, 180.0, ROOF),
        group("Clești", 80.0, 180.0, ROOF),
        group("Contrafișe", 100.0, 100.0, None),
    ];
    let mut f = Frame::new();
    let bx = brace_xs(&frames, br, l);
    for (letter, y) in [("A", yb), ("B", w - yb)] {
        for (k, &x) in frames.iter().enumerate() {
            f.post(&format!("Stâlp {letter}{}", k + 1), (x, y, hb), br);
        }
        f.braced_beam(&format!("Pană {letter}"), &raf_x, &bx, (y, hb), br, l);
    }
    for (k, &x) in raf_x.iter().enumerate() {
        let ridge = f.b.node(x, w / 2.0, hr);
        let k = k + 1;
        let mut at_break = [0; 2];
        for (side, (letter, foot, y)) in [("A", 0.0, yb), ("B", w, w - yb)].into_iter().enumerate()
        {
            let (nf, nb) = (f.b.node(x, foot, 0.0), f.b.node(x, y, hb));
            f.supports.push(Support::pinned(nf));
            f.b.bar(format!("Căprior de jos {letter}{k}"), nf, nb, 2, true, true);
            f.b.bar(
                format!("Căprior de sus {letter}{k}"),
                nb,
                ridge,
                3,
                true,
                true,
            );
            at_break[side] = nb;
        }
        for bar in f.b.bars.iter_mut().rev().take(4) {
            bar.restraint_z = Some(BATTENS);
        }
        f.b.bar(
            format!("Clește {k}"),
            at_break[0],
            at_break[1],
            4,
            true,
            true,
        );
        // coama e ținută în lungul ei de astereală / șipci
        f.supports.push(Support {
            node: ridge,
            ux: true,
            ..Default::default()
        });
    }
    // vântul din fața A: apăsarea cade doar pe fața A, pe fața B e sucțiune
    let faces = |leeward: bool| {
        let mut a = p.actions.clone();
        for (_, cp) in a.wind.iter_mut().filter(|(_, cp)| leeward && *cp > 0.0) {
            *cp = -LEEWARD_SUCTION;
        }
        roof_loads(&a, p.roof_dead)
    };
    let mut n = |x: f64, y: f64, z: f64| f.b.node(x, y, z);
    let mut surfaces = vec![
        surface(
            "Fața A jos",
            vec![
                n(0.0, 0.0, 0.0),
                n(l, 0.0, 0.0),
                n(l, yb, hb),
                n(0.0, yb, hb),
            ],
            faces(false),
        ),
        surface(
            "Fața A sus",
            vec![
                n(0.0, yb, hb),
                n(l, yb, hb),
                n(l, w / 2.0, hr),
                n(0.0, w / 2.0, hr),
            ],
            faces(false),
        ),
        surface(
            "Fața B sus",
            vec![
                n(l, w - yb, hb),
                n(0.0, w - yb, hb),
                n(0.0, w / 2.0, hr),
                n(l, w / 2.0, hr),
            ],
            faces(true),
        ),
        surface(
            "Fața B jos",
            vec![
                n(l, w, 0.0),
                n(0.0, w, 0.0),
                n(0.0, w - yb, hb),
                n(l, w - yb, hb),
            ],
            faces(true),
        ),
    ];
    if let Some(action) = p.actions.dead.filter(|_| p.ceiling_dead > 0.0) {
        surfaces.push(surface(
            "Tavan",
            vec![
                n(0.0, yb, hb),
                n(l, yb, hb),
                n(l, w - yb, hb),
                n(0.0, w - yb, hb),
            ],
            vec![SurfaceLoad::Area {
                action,
                value: p.ceiling_dead,
                projected: false,
            }
            .into()],
        ));
    }
    Ok(f.done(5, sections, surfaces))
}

#[cfg(test)]
mod tests;
