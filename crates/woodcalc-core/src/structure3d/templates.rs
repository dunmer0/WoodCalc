//! Șabloane parametrice pentru structurile spațiale: garaj / copertină pe stâlpi cu contrafișe
//! și foișor poligonal. Generează nodurile, barele, secțiunile, reazemele și suprafețele de
//! încărcare; utilizatorul le modifică apoi liber.
//!
//! Alegerile de modelare (ale șablonului, se pot schimba pe fiecare bară):
//! - stâlpii sunt continui, articulați la bază (reazem fix pe X, Y, Z);
//! - grinzile (pane de streașină, cosoroabe, grinzi transversale, coama) reazemă articulat pe
//!   stâlpi și sunt continue între ei; căpriorii, popii și contrafișele sunt articulați la capete;
//! - contrafișele sunt la 45°, cu lungimea dată pe fiecare latură (pe stâlp și pe grindă).

use serde::{Deserialize, Serialize};
use wc_common::units::mm;
use wc_common::ServiceClass;
use wc_ec5::sls::DeflectionCategory;
use wc_ec5::{MemberDesign, Stability};
use wc_frame3d::{Node, Support};
use wc_materials::{RectSection, StrengthClass};

use crate::structure3d::{SectionGroup, StructBar, Surface, SurfaceLoad, ZonedLoad};

/// Acțiunile proiectului pe care șablonul pune încărcările suprafețelor.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TemplateActions {
    /// Permanentă (învelitoarea)
    #[serde(default)]
    pub dead: Option<usize>,
    #[serde(default)]
    pub snow: Option<usize>,
    /// Utila (terase)
    #[serde(default)]
    pub imposed: Option<usize>,
    /// Vântul: (acțiune, c_p)
    #[serde(default)]
    pub wind: Vec<(usize, f64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GarageRoof {
    /// O apă, panta în sus pe Y
    Monopitch,
    /// Două ape, coama pe X
    Duopitch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GarageParams {
    /// Lungimea, pe X [m]
    pub length: f64,
    /// Lățimea, pe Y [m]
    pub width: f64,
    /// Înălțimea stâlpilor (la streașină) [m]
    pub height: f64,
    pub roof: GarageRoof,
    pub slope_deg: f64,
    /// Distanța maximă dintre stâlpi, pe lungime [m]
    pub post_spacing: f64,
    /// Interaxul căpriorilor [m]
    pub rafter_spacing: f64,
    /// Lungimea contrafișei pe fiecare latură (pe stâlp și pe grindă) [m]; 0 = fără
    pub brace: f64,
    /// Învelitoarea + astereala [kN/m²]
    pub roof_dead: f64,
    #[serde(default)]
    pub actions: TemplateActions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GazeboParams {
    /// Numărul de laturi (stâlpi): 4, 6, 8…
    pub sides: usize,
    /// Raza cercului pe care stau stâlpii [m]
    pub radius: f64,
    pub height: f64,
    pub slope_deg: f64,
    pub brace: f64,
    pub roof_dead: f64,
    #[serde(default)]
    pub actions: TemplateActions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TemplateModel {
    pub nodes: Vec<Node>,
    pub bars: Vec<StructBar>,
    pub sections: Vec<SectionGroup>,
    pub supports: Vec<Support>,
    pub surfaces: Vec<Surface>,
    /// Ce nu s-a putut pune în model
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Grupul de secțiuni al unei piese din șarpantă, fără datele de stabilitate din calculul 2D.
pub(crate) fn roof_section(
    name: &str,
    m: &MemberDesign,
    sls: Option<DeflectionCategory>,
) -> SectionGroup {
    SectionGroup {
        fire: None,
        name: name.into(),
        member: MemberDesign {
            stability: Stability::default(),
            ..m.clone()
        },
        sls,
        pieces: 1,
        spacing: None,
        joined: None,
        steel: None,
    }
}

pub(crate) fn group(name: &str, b: f64, h: f64, sls: Option<DeflectionCategory>) -> SectionGroup {
    SectionGroup {
        fire: None,
        name: name.into(),
        member: MemberDesign {
            material: StrengthClass::C24,
            section: RectSection { b: mm(b), h: mm(h) },
            service_class: ServiceClass::SC2,
            k_sys: 1.0,
            stability: Stability::default(),
            bearing: None,
        },
        sls,
        pieces: 1,
        spacing: None,
        joined: None,
        steel: None,
    }
}

pub(crate) struct Builder {
    pub(crate) nodes: Vec<Node>,
    pub(crate) bars: Vec<StructBar>,
}

impl Builder {
    pub(crate) fn node(&mut self, x: f64, y: f64, z: f64) -> usize {
        if let Some(k) = self.nodes.iter().position(|n| {
            (n.x - x).abs() < 1e-6 && (n.y - y).abs() < 1e-6 && (n.z - z).abs() < 1e-6
        }) {
            return k;
        }
        self.nodes.push(Node { x, y, z });
        self.nodes.len() - 1
    }
    pub(crate) fn bar(
        &mut self,
        name: String,
        i: usize,
        j: usize,
        section: usize,
        hi: bool,
        hj: bool,
    ) -> usize {
        self.bars.push(StructBar {
            name,
            i,
            j,
            section,
            hinge_i: hi,
            hinge_j: hj,
            roll_deg: 0.0,
            beta_y: 1.0,
            beta_z: 1.0,
            restraint_z: None,
            ltb_braced: false,
            end_i: Default::default(),
            end_j: Default::default(),
            tension_only: false,
            compression_only: false,
            ecc: None,
            opn: None,
        });
        self.bars.len() - 1
    }
    /// O grindă continuă între nodurile date (sortate în lungul ei), cu articulații la nodurile
    /// din `hinged` (capetele pe stâlpi).
    pub(crate) fn chain(&mut self, name: &str, pts: &[usize], section: usize, hinged_ends: bool) {
        for w in 0..pts.len().saturating_sub(1) {
            let hi = hinged_ends && w == 0;
            let hj = hinged_ends && w == pts.len() - 2;
            self.bar(
                if pts.len() > 2 {
                    format!("{name} · {}", w + 1)
                } else {
                    name.to_string()
                },
                pts[w],
                pts[w + 1],
                section,
                hi,
                hj,
            );
        }
    }
}

/// Lungimea contrafișei pe stâlp și pe grindă: cel mult `limit`. Sub 5 cm nu se mai pune
/// contrafișă, pentru că nodurile ei s-ar confunda cu cele ale stâlpului.
fn brace_length(brace: f64, limit: f64) -> f64 {
    let br = brace.max(0.0).min(limit);
    if br < 0.05 {
        0.0
    } else {
        br
    }
}

pub(crate) fn sorted_unique(mut v: Vec<f64>, lo: f64, hi: f64) -> Vec<f64> {
    v.retain(|x| *x >= lo - 1e-9 && *x <= hi + 1e-9);
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    v
}

pub(crate) fn roof_loads(a: &TemplateActions, dead: f64) -> Vec<ZonedLoad> {
    let mut out = Vec::new();
    if let Some(g) = a.dead {
        if dead > 0.0 {
            out.push(SurfaceLoad::Area {
                action: g,
                value: dead,
                projected: false,
            });
        }
    }
    if let Some(s) = a.snow {
        out.push(SurfaceLoad::Snow {
            action: s,
            factor: 1.0,
        });
    }
    for &(w, cp) in &a.wind {
        out.push(SurfaceLoad::Wind { action: w, cp });
    }
    out.into_iter().map(Into::into).collect()
}

/// Garaj / copertină pe stâlpi: două rânduri de stâlpi pe lungime, pane de streașină, căpriori,
/// la două ape grinzi transversale cu popi sub coamă; contrafișe pe ambele direcții.
pub fn garage(p: &GarageParams) -> Result<TemplateModel, String> {
    let (l, w, h) = (p.length, p.width, p.height);
    if !(l > 0.5 && w > 0.5 && h > 0.5) {
        return Err("dimensiunile garajului sunt prea mici".into());
    }
    let tan = p.slope_deg.to_radians().tan();
    let nbay = (l / p.post_spacing.max(0.5)).ceil().max(1.0) as usize;
    let post_x: Vec<f64> = (0..=nbay).map(|k| l * k as f64 / nbay as f64).collect();
    let nraf = (l / p.rafter_spacing.max(0.2)).ceil().max(1.0) as usize;
    let raf_x: Vec<f64> = (0..=nraf).map(|k| l * k as f64 / nraf as f64).collect();
    let br = brace_length(p.brace, (h * 0.45).min(l / nbay as f64 * 0.45));
    let duo = p.roof == GarageRoof::Duopitch;
    let mut sections = vec![
        // stâlpii și grinda transversală: cât să treacă prinderea lor la vântul pe o singură parte
        group("Stâlpi", 200.0, 200.0, None),
        group(
            "Pane de streașină",
            120.0,
            200.0,
            Some(DeflectionCategory::RaftersAndPurlins),
        ),
        group(
            "Căpriori",
            80.0,
            160.0,
            Some(DeflectionCategory::RaftersAndPurlins),
        ),
        group("Contrafișe", 100.0, 100.0, None),
    ];
    let (s_post, s_beam, s_raf, s_brace) = (0, 1, 2, 3);
    let (s_tie, s_king, s_ridge) = if duo {
        sections.push(group(
            "Grinzi transversale",
            140.0,
            200.0,
            Some(DeflectionCategory::RaftersAndPurlins),
        ));
        sections.push(group("Popi", 120.0, 120.0, None));
        sections.push(group(
            "Coamă",
            120.0,
            200.0,
            Some(DeflectionCategory::RaftersAndPurlins),
        ));
        (4, 5, 6)
    } else {
        sections.push(group(
            "Grinzi transversale",
            120.0,
            200.0,
            Some(DeflectionCategory::RaftersAndPurlins),
        ));
        (4, usize::MAX, usize::MAX)
    };
    let mut b = Builder {
        nodes: Vec::new(),
        bars: Vec::new(),
    };
    // înălțimea streșinii pe fiecare rând de stâlpi
    let z_at = |y: f64| if duo { h } else { h + y * tan };
    let rows = [0.0, w];
    let mut supports = Vec::new();
    let mut brace_pts: Vec<(usize, usize)> = Vec::new(); // (nod pe stâlp, nod pe grindă)
                                                         // stâlpii
    for (ri, &y) in rows.iter().enumerate() {
        let zt = z_at(y);
        for (k, &x) in post_x.iter().enumerate() {
            let n0 = b.node(x, y, 0.0);
            let nt = b.node(x, y, zt);
            supports.push(Support::pinned(n0));
            let name = format!("Stâlp {}{}", if ri == 0 { "A" } else { "B" }, k + 1);
            if br > 0.0 {
                let nb = b.node(x, y, zt - br);
                b.chain(&name, &[n0, nb, nt], s_post, false);
            } else {
                b.bar(name, n0, nt, s_post, false, false);
            }
        }
    }
    // panele de streașină pe X (noduri la stâlpi, căpriori și contrafișe)
    for (ri, &y) in rows.iter().enumerate() {
        let zt = z_at(y);
        let mut xs: Vec<f64> = post_x.iter().chain(raf_x.iter()).copied().collect();
        if br > 0.0 {
            for &x in &post_x {
                xs.push(x - br);
                xs.push(x + br);
            }
        }
        let xs = sorted_unique(xs, 0.0, l);
        let ids: Vec<usize> = xs.iter().map(|&x| b.node(x, y, zt)).collect();
        // bucăți între stâlpi, articulate pe stâlpi
        let posts: Vec<usize> = post_x.iter().map(|&x| b.node(x, y, zt)).collect();
        let name = format!("Pană streașină {}", if ri == 0 { "A" } else { "B" });
        for k in 0..posts.len() - 1 {
            let a = ids.iter().position(|&q| q == posts[k]).unwrap();
            let c = ids.iter().position(|&q| q == posts[k + 1]).unwrap();
            b.chain(&format!("{name}{}", k + 1), &ids[a..=c], s_beam, true);
        }
        if br > 0.0 {
            for &x in &post_x {
                let np = b.node(x, y, zt - br);
                for xx in [x - br, x + br] {
                    if xx > -1e-9 && xx < l + 1e-9 {
                        brace_pts.push((np, b.node(xx, y, zt)));
                    }
                }
            }
        }
    }
    // cadrele transversale la fiecare rând de stâlpi
    let hr = h + w / 2.0 * tan;
    for (k, &x) in post_x.iter().enumerate() {
        let (ta, tb) = (b.node(x, 0.0, z_at(0.0)), b.node(x, w, z_at(w)));
        let mut ys = vec![0.0, w];
        if duo {
            ys.push(w / 2.0);
        }
        if br > 0.0 {
            ys.push(br);
            ys.push(w - br);
        }
        let ys = sorted_unique(ys, 0.0, w);
        let ids: Vec<usize> = ys.iter().map(|&y| b.node(x, y, z_at(y))).collect();
        debug_assert!(ids[0] == ta && *ids.last().unwrap() == tb);
        b.chain(&format!("Grindă transversală {}", k + 1), &ids, s_tie, true);
        if br > 0.0 {
            brace_pts.push((b.node(x, 0.0, z_at(0.0) - br), b.node(x, br, z_at(br))));
            brace_pts.push((b.node(x, w, z_at(w) - br), b.node(x, w - br, z_at(w - br))));
        }
        if duo {
            let nb = b.node(x, w / 2.0, h);
            let nr = b.node(x, w / 2.0, hr);
            let kb = (hr - h) * 0.4;
            if br > 0.0 && kb > 0.15 {
                let nk = b.node(x, w / 2.0, hr - kb.min(br));
                b.bar(format!("Popă {} · 1", k + 1), nb, nk, s_king, true, false);
                b.bar(format!("Popă {} · 2", k + 1), nk, nr, s_king, false, true);
                for xx in [x - kb.min(br), x + kb.min(br)] {
                    if xx > -1e-9 && xx < l + 1e-9 {
                        brace_pts.push((nk, b.node(xx, w / 2.0, hr)));
                    }
                }
            } else {
                b.bar(format!("Popă {}", k + 1), nb, nr, s_king, true, true);
            }
        }
    }
    // coama
    if duo {
        let mut xs: Vec<f64> = post_x.iter().chain(raf_x.iter()).copied().collect();
        let kb = ((hr - h) * 0.4).min(br);
        if br > 0.0 && (hr - h) * 0.4 > 0.15 {
            for &x in &post_x {
                xs.push(x - kb);
                xs.push(x + kb);
            }
        }
        let xs = sorted_unique(xs, 0.0, l);
        let ids: Vec<usize> = xs.iter().map(|&x| b.node(x, w / 2.0, hr)).collect();
        let posts: Vec<usize> = post_x.iter().map(|&x| b.node(x, w / 2.0, hr)).collect();
        for k in 0..posts.len() - 1 {
            let a = ids.iter().position(|&q| q == posts[k]).unwrap();
            let c = ids.iter().position(|&q| q == posts[k + 1]).unwrap();
            b.chain(&format!("Coamă {}", k + 1), &ids[a..=c], s_ridge, true);
        }
    }
    // căpriorii (cei din dreptul cadrelor transversale sunt chiar grinzile transversale la o apă)
    for (k, &x) in raf_x.iter().enumerate() {
        let on_frame = post_x.iter().any(|&px| (px - x).abs() < 1e-3);
        if duo {
            let (na, nr, nb) = (b.node(x, 0.0, h), b.node(x, w / 2.0, hr), b.node(x, w, h));
            b.bar(format!("Căprior A{}", k + 1), na, nr, s_raf, true, true);
            b.bar(format!("Căprior B{}", k + 1), nb, nr, s_raf, true, true);
        } else if !on_frame {
            let (na, nb) = (b.node(x, 0.0, z_at(0.0)), b.node(x, w, z_at(w)));
            b.bar(format!("Căprior {}", k + 1), na, nb, s_raf, true, true);
        }
    }
    for (k, (a, c)) in brace_pts.iter().enumerate() {
        b.bar(format!("Contrafișă {}", k + 1), *a, *c, s_brace, true, true);
    }
    // suprafețele acoperișului
    let loads = roof_loads(&p.actions, p.roof_dead);
    let mut surfaces = Vec::new();
    if duo {
        let (a0, a1, r1, r0) = (
            b.node(0.0, 0.0, h),
            b.node(l, 0.0, h),
            b.node(l, w / 2.0, hr),
            b.node(0.0, w / 2.0, hr),
        );
        let (b0, b1) = (b.node(0.0, w, h), b.node(l, w, h));
        surfaces.push(Surface {
            name: "Apa A".into(),
            nodes: vec![a0, a1, r1, r0],
            carriers: None,
            loads: loads.clone(),
            openings: Vec::new(),
            bracing: None,
        });
        surfaces.push(Surface {
            name: "Apa B".into(),
            nodes: vec![b1, b0, r0, r1],
            carriers: None,
            openings: Vec::new(),
            bracing: None,
            loads,
        });
    } else {
        let (a0, a1, b1, b0) = (
            b.node(0.0, 0.0, z_at(0.0)),
            b.node(l, 0.0, z_at(0.0)),
            b.node(l, w, z_at(w)),
            b.node(0.0, w, z_at(w)),
        );
        surfaces.push(Surface {
            name: "Acoperiș".into(),
            nodes: vec![a0, a1, b1, b0],
            carriers: None,
            openings: Vec::new(),
            bracing: None,
            loads,
        });
    }
    let _ = (s_king, s_ridge);
    Ok(TemplateModel {
        nodes: b.nodes,
        bars: b.bars,
        sections,
        supports,
        surfaces,
        warnings: Vec::new(),
    })
}

/// Foișor poligonal: stâlpi pe un cerc, cosoroabă de jur împrejur, căpriori de colț până în
/// vârf, contrafișe de la stâlpi la cosoroabă pe ambele laturi.
pub fn gazebo(p: &GazeboParams) -> Result<TemplateModel, String> {
    let n = p.sides;
    if !(3..=16).contains(&n) {
        return Err("foișorul trebuie să aibă între 3 și 16 laturi".into());
    }
    if !(p.radius > 0.3 && p.height > 0.5) {
        return Err("dimensiunile foișorului sunt prea mici".into());
    }
    let tan = p.slope_deg.to_radians().tan();
    // panta e a fețelor: înălțimea vârfului din apotemă
    let apothem = p.radius * (std::f64::consts::PI / n as f64).cos();
    let side = 2.0 * p.radius * (std::f64::consts::PI / n as f64).sin();
    let h = p.height;
    let zr = h + apothem * tan;
    let br = brace_length(p.brace, (h * 0.45).min(side * 0.4));
    let sections = vec![
        group("Stâlpi", 150.0, 150.0, None),
        group(
            "Cosoroabă",
            120.0,
            180.0,
            Some(DeflectionCategory::RaftersAndPurlins),
        ),
        group(
            "Căpriori de colț",
            100.0,
            200.0,
            Some(DeflectionCategory::RaftersAndPurlins),
        ),
        group("Contrafișe", 100.0, 100.0, None),
    ];
    let mut b = Builder {
        nodes: Vec::new(),
        bars: Vec::new(),
    };
    let corner = |k: usize| {
        // primul colț pe direcția −Y·rotit, ca o latură să fie paralelă cu X
        let a =
            std::f64::consts::PI * (2.0 * k as f64 + 1.0) / n as f64 - std::f64::consts::FRAC_PI_2;
        (p.radius * a.cos(), p.radius * a.sin())
    };
    let mut supports = Vec::new();
    let mut tops = Vec::new();
    let mut braces_at = Vec::new();
    for k in 0..n {
        let (x, y) = corner(k);
        let n0 = b.node(x, y, 0.0);
        let nt = b.node(x, y, h);
        supports.push(Support::pinned(n0));
        if br > 0.0 {
            let nb = b.node(x, y, h - br);
            b.chain(&format!("Stâlp {}", k + 1), &[n0, nb, nt], 0, false);
            braces_at.push(nb);
        } else {
            b.bar(format!("Stâlp {}", k + 1), n0, nt, 0, false, false);
        }
        tops.push(nt);
    }
    let apex = b.node(0.0, 0.0, zr);
    let mut brace_pts = Vec::new();
    for k in 0..n {
        let (x0, y0) = corner(k);
        let (x1, y1) = corner((k + 1) % n);
        let mut ids = vec![tops[k]];
        if br > 0.0 {
            let t = br / side;
            let p1 = b.node(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, h);
            let p2 = b.node(x1 + (x0 - x1) * t, y1 + (y0 - y1) * t, h);
            ids.extend([p1, p2]);
            brace_pts.push((braces_at[k], p1));
            brace_pts.push((braces_at[(k + 1) % n], p2));
        }
        ids.push(tops[(k + 1) % n]);
        b.chain(&format!("Cosoroabă {}", k + 1), &ids, 1, true);
    }
    for (k, &top) in tops.iter().enumerate() {
        b.bar(
            format!("Căprior de colț {}", k + 1),
            top,
            apex,
            2,
            true,
            true,
        );
    }
    for (k, (a, c)) in brace_pts.iter().enumerate() {
        b.bar(format!("Contrafișă {}", k + 1), *a, *c, 3, true, true);
    }
    let loads = roof_loads(&p.actions, p.roof_dead);
    let surfaces = (0..n)
        .map(|k| Surface {
            name: format!("Fața {}", k + 1),
            nodes: vec![tops[k], tops[(k + 1) % n], apex],
            carriers: None,
            loads: loads.clone(),
            openings: Vec::new(),
            bracing: None,
        })
        .collect();
    Ok(TemplateModel {
        nodes: b.nodes,
        bars: b.bars,
        sections,
        supports,
        surfaces,
        warnings: Vec::new(),
    })
}
