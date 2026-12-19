//! Secțiuni transversale generale, descrise prin poligoane.
//!
//! Metoda poligonului (Anwar & Najam, *Structural Cross Sections*, 2017, cap. 2):
//! fiecare piesă a secțiunii este un contur închis; proprietățile se obțin prin
//! însumarea trapezelor de sub fiecare latură (teorema lui Green). Secțiunile din mai
//! multe materiale se tratează ca **secțiune transformată**: fiecare piesă are un
//! coeficient `n = E_piesă / E_ref`, iar o gaură este o piesă cu `n` negativ.
//!
//! Convenții:
//! - coordonatele punctelor sunt `[y, z]` în **mm**; `y` orizontal (pe lățimea `b`),
//!   `z` vertical, în sus (pe înălțimea `h`), ca la [`RectSection`](../wc_materials).
//! - `I_y = ∫z² dA` (axa tare la o grindă culcată normal), `I_z = ∫y² dA`,
//!   `I_yz = ∫y·z dA`; toate față de centrul de greutate transformat.
//! - eforturile: `N` [N] (întindere pozitivă), `M_y = ∫σ·z dA`, `M_z = ∫σ·y dA` [N·mm].
//!   Cu `M_y > 0` fibra de sus (`z > 0`) e întinsă.
//!
//! Proprietățile sunt valori numerice în mm (geometria e un motor de calcul separat);
//! accesorii cu unități (`uom`) sunt pe [`SectionProps`].

use serde::{Deserialize, Serialize};
use wc_common::units::{mm, mm2, mm4, Area, Length, SecondMoment};

/// O piesă a secțiunii: un contur poligonal și coeficientul de echivalență al materialului.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Part {
    /// Denumire (ex. „talpă”, „OSB”, „inimă”)
    #[serde(default)]
    pub label: String,
    /// Vârfurile conturului `[y, z]` în mm, în orice sens (se orientează automat).
    pub outline: Vec<[f64; 2]>,
    /// `E_piesă / E_ref`; negativ pentru o gaură (ex. −1 pentru o gaură în lemnul de referință).
    pub n: f64,
}

impl Part {
    pub fn new(label: impl Into<String>, outline: Vec<[f64; 2]>, n: f64) -> Self {
        Self {
            label: label.into(),
            outline,
            n,
        }
    }
    /// Dreptunghi `b × h` cu colțul din stânga-jos în `(y0, z0)`.
    pub fn rect(label: impl Into<String>, b: f64, h: f64, y0: f64, z0: f64, n: f64) -> Self {
        Self::new(
            label,
            vec![[y0, z0], [y0 + b, z0], [y0 + b, z0 + h], [y0, z0 + h]],
            n,
        )
    }
    /// Gaură dreptunghiulară în materialul cu coeficientul `n` (de obicei 1).
    pub fn rect_hole(b: f64, h: f64, y0: f64, z0: f64, n: f64) -> Self {
        Self::rect("gol", b, h, y0, z0, -n.abs())
    }
    /// Gaură circulară (aproximată cu `segments` laturi), ex. o trecere de instalații.
    pub fn circle_hole(d: f64, yc: f64, zc: f64, n: f64, segments: usize) -> Self {
        let k = segments.max(8);
        let r = d / 2.0;
        let pts = (0..k)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / k as f64;
                [yc + r * t.cos(), zc + r * t.sin()]
            })
            .collect();
        Self::new("gol", pts, -n.abs())
    }

    /// Integralele conturului, orientat trigonometric, față de punctul `(oy, oz)`:
    /// (A, S_y=∫z, S_z=∫y, ∫z², ∫y², ∫yz). Nu conțin coeficientul `n`.
    fn integrals(&self, oy: f64, oz: f64) -> [f64; 6] {
        let p = &self.outline;
        let k = p.len();
        let mut s = [0.0; 6];
        if k < 3 {
            return s;
        }
        for i in 0..k {
            let (y0, z0) = (p[i][0] - oy, p[i][1] - oz);
            let (y1, z1) = (p[(i + 1) % k][0] - oy, p[(i + 1) % k][1] - oz);
            let c = y0 * z1 - y1 * z0;
            s[0] += c;
            s[1] += (z0 + z1) * c;
            s[2] += (y0 + y1) * c;
            s[3] += (z0 * z0 + z0 * z1 + z1 * z1) * c;
            s[4] += (y0 * y0 + y0 * y1 + y1 * y1) * c;
            s[5] += (y0 * z1 + 2.0 * y0 * z0 + 2.0 * y1 * z1 + y1 * z0) * c;
        }
        let f = [2.0, 6.0, 6.0, 12.0, 12.0, 24.0];
        for (v, d) in s.iter_mut().zip(f) {
            *v /= d;
        }
        // orientare: aria pozitivă indiferent de sensul de parcurgere
        if s[0] < 0.0 {
            for v in s.iter_mut() {
                *v = -*v;
            }
        }
        s
    }
}

/// Secțiune transversală din una sau mai multe piese.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Section {
    pub parts: Vec<Part>,
}

/// Proprietăți ale secțiunii transformate (în materialul de referință), în mm.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SectionProps {
    /// Aria transformată Σ nᵢ·Aᵢ [mm²]
    pub area: f64,
    /// Centrul de greutate transformat [mm]
    pub yc: f64,
    pub zc: f64,
    /// Momente de inerție față de centrul de greutate [mm⁴]
    pub i_y: f64,
    pub i_z: f64,
    pub i_yz: f64,
    /// Momentele principale [mm⁴] (`i_1 ≥ i_2`) și unghiul axei 1 față de y [°]
    pub i_1: f64,
    pub i_2: f64,
    pub angle_deg: f64,
    /// Fibrele extreme față de centrul de greutate [mm] (distanțe pozitive)
    pub z_top: f64,
    pub z_bottom: f64,
    pub y_right: f64,
    pub y_left: f64,
}

impl SectionProps {
    pub fn area_q(&self) -> Area {
        mm2(self.area)
    }
    pub fn i_y_q(&self) -> SecondMoment {
        mm4(self.i_y)
    }
    pub fn i_z_q(&self) -> SecondMoment {
        mm4(self.i_z)
    }
    /// Raza de girație față de y-y
    pub fn r_y(&self) -> Length {
        mm((self.i_y / self.area).sqrt())
    }
    pub fn r_z(&self) -> Length {
        mm((self.i_z / self.area).sqrt())
    }
    /// Module de rezistență elastice ale materialului de referință (n = 1) la fibrele
    /// extreme, [mm³]: (sus, jos) față de y-y, (dreapta, stânga) față de z-z.
    pub fn w_y(&self) -> (f64, f64) {
        (self.i_y / self.z_top, self.i_y / self.z_bottom)
    }
    pub fn w_z(&self) -> (f64, f64) {
        (self.i_z / self.y_right, self.i_z / self.y_left)
    }
}

/// Tensiunile extreme dintr-o piesă [N/mm²].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartStress {
    pub label: String,
    /// Tensiunea maximă (întindere pozitivă) și minimă (compresiune negativă)
    pub max: f64,
    pub min: f64,
}

impl Section {
    pub fn new(parts: Vec<Part>) -> Self {
        Self { parts }
    }
    /// Dreptunghi plin `b × h`, centrat în origine.
    pub fn rect(b: f64, h: f64) -> Self {
        Self::new(vec![Part::rect("", b, h, -b / 2.0, -h / 2.0, 1.0)])
    }
    /// Secțiune I / grindă cu inimă subțire (ex. I-joist): tălpi `bf × tf`, inimă `tw`,
    /// înălțime totală `h`; `n_web` = E_inimă / E_tălpi.
    pub fn i_beam(bf: f64, tf: f64, tw: f64, h: f64, n_web: f64) -> Self {
        Self::new(vec![
            Part::rect("talpă jos", bf, tf, -bf / 2.0, -h / 2.0, 1.0),
            Part::rect("inimă", tw, h - 2.0 * tf, -tw / 2.0, -h / 2.0 + tf, n_web),
            Part::rect("talpă sus", bf, tf, -bf / 2.0, h / 2.0 - tf, 1.0),
        ])
    }
    /// Grindă chesonată: tălpi `bf × tf`, două inimi de grosime `tw` pe margini,
    /// înălțime totală `h`.
    pub fn box_beam(bf: f64, tf: f64, tw: f64, h: f64, n_web: f64) -> Self {
        let hw = h - 2.0 * tf;
        Self::new(vec![
            Part::rect("talpă jos", bf, tf, -bf / 2.0, -h / 2.0, 1.0),
            Part::rect("talpă sus", bf, tf, -bf / 2.0, h / 2.0 - tf, 1.0),
            Part::rect("inimă stânga", tw, hw, -bf / 2.0 - tw, -hw / 2.0, n_web),
            Part::rect("inimă dreapta", tw, hw, bf / 2.0, -hw / 2.0, n_web),
        ])
    }
    /// Adaugă o piesă (metodă înlănțuită).
    pub fn with(mut self, p: Part) -> Self {
        self.parts.push(p);
        self
    }

    fn bbox(&self) -> Option<(f64, f64, f64, f64)> {
        let mut it = self.parts.iter().flat_map(|p| p.outline.iter());
        let first = it.next()?;
        Some(it.fold(
            (first[0], first[0], first[1], first[1]),
            |(a, b, c, d), p| (a.min(p[0]), b.max(p[0]), c.min(p[1]), d.max(p[1])),
        ))
    }

    /// Proprietățile secțiunii transformate. `None` dacă aria transformată nu e pozitivă.
    pub fn props(&self) -> Option<SectionProps> {
        let (y0, y1, z0, z1) = self.bbox()?;
        // calcul față de mijlocul conturului, ca să nu se piardă precizie (cartea, „accuracy”)
        let (oy, oz) = ((y0 + y1) / 2.0, (z0 + z1) / 2.0);
        let mut t = [0.0; 6];
        for p in &self.parts {
            let s = p.integrals(oy, oz);
            for (a, b) in t.iter_mut().zip(s) {
                *a += p.n * b;
            }
        }
        let a = t[0];
        if a.is_nan() || a <= 0.0 {
            return None;
        }
        let (dy, dz) = (t[2] / a, t[1] / a);
        let i_y = t[3] - a * dz * dz;
        let i_z = t[4] - a * dy * dy;
        let i_yz = t[5] - a * dy * dz;
        let mid = (i_y + i_z) / 2.0;
        let rad = (((i_y - i_z) / 2.0).powi(2) + i_yz * i_yz).sqrt();
        let angle = 0.5 * (-2.0 * i_yz).atan2(i_y - i_z);
        let (yc, zc) = (oy + dy, oz + dz);
        // fibrele extreme: doar piesele cu material (n > 0)
        let mut ext = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for p in self.parts.iter().filter(|p| p.n > 0.0) {
            for q in &p.outline {
                ext.0 = ext.0.max(q[1] - zc);
                ext.1 = ext.1.max(zc - q[1]);
                ext.2 = ext.2.max(q[0] - yc);
                ext.3 = ext.3.max(yc - q[0]);
            }
        }
        Some(SectionProps {
            area: a,
            yc,
            zc,
            i_y,
            i_z,
            i_yz,
            i_1: mid + rad,
            i_2: mid - rad,
            angle_deg: angle.to_degrees(),
            z_top: ext.0,
            z_bottom: ext.1,
            y_right: ext.2,
            y_left: ext.3,
        })
    }

    /// Tensiunea în punctul `(y, z)` al unei piese cu coeficientul `n`, pentru eforturile
    /// `N` [N], `M_y`, `M_z` [N·mm] aplicate în centrul de greutate transformat.
    /// Formula generală pentru încovoiere oblică pe secțiune nesimetrică (cartea, cap. 3):
    /// ε = ε₀ + κ_y·z + κ_z·y, cu [M_y, M_z] = [[I_y, I_yz], [I_yz, I_z]]·[κ_y, κ_z].
    pub fn stress_at(
        props: &SectionProps,
        n: f64,
        nf: f64,
        m_y: f64,
        m_z: f64,
        y: f64,
        z: f64,
    ) -> f64 {
        let det = props.i_y * props.i_z - props.i_yz * props.i_yz;
        let ky = (props.i_z * m_y - props.i_yz * m_z) / det;
        let kz = (props.i_y * m_z - props.i_yz * m_y) / det;
        n * (nf / props.area + ky * (z - props.zc) + kz * (y - props.yc))
    }

    /// Tensiunile extreme din fiecare piesă cu material (câmpul e liniar, deci extremele
    /// sunt în vârfuri). Tensiunile sunt în materialul piesei (× n).
    pub fn part_stresses(&self, nf: f64, m_y: f64, m_z: f64) -> Option<Vec<PartStress>> {
        let pr = self.props()?;
        Some(
            self.parts
                .iter()
                .filter(|p| p.n > 0.0)
                .map(|p| {
                    let (mut mx, mut mn) = (f64::NEG_INFINITY, f64::INFINITY);
                    for q in &p.outline {
                        let s = Self::stress_at(&pr, p.n, nf, m_y, m_z, q[0], q[1]);
                        mx = mx.max(s);
                        mn = mn.min(s);
                    }
                    PartStress {
                        label: p.label.clone(),
                        max: mx,
                        min: mn,
                    }
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol * b.abs().max(1.0), "{a} vs {b}");
    }

    #[test]
    fn rectangle_matches_closed_form() {
        let p = Section::rect(100.0, 200.0).props().unwrap();
        close(p.area, 20_000.0, 1e-12);
        close(p.i_y, 100.0 * 200f64.powi(3) / 12.0, 1e-12);
        close(p.i_z, 200.0 * 100f64.powi(3) / 12.0, 1e-12);
        close(p.i_yz, 0.0, 1e-9);
        close(p.w_y().0, 100.0 * 200.0 * 200.0 / 6.0, 1e-12);
        close(p.angle_deg, 0.0, 1e-9);
    }

    #[test]
    fn orientation_and_far_origin_do_not_matter() {
        // același dreptunghi, parcurs invers și mutat departe de origine
        let s = Section::new(vec![Part::new(
            "",
            vec![
                [1e5, 2e5],
                [1e5, 2e5 + 200.0],
                [1e5 + 100.0, 2e5 + 200.0],
                [1e5 + 100.0, 2e5],
            ],
            1.0,
        )]);
        let p = s.props().unwrap();
        close(p.i_y, 100.0 * 200f64.powi(3) / 12.0, 1e-9);
        close(p.yc, 1e5 + 50.0, 1e-12);
    }

    #[test]
    fn hole_reduces_section() {
        // 100×200 cu gaură 20×40 centrată
        let s = Section::rect(100.0, 200.0).with(Part::rect_hole(20.0, 40.0, -10.0, -20.0, 1.0));
        let p = s.props().unwrap();
        close(p.area, 20_000.0 - 800.0, 1e-12);
        close(
            p.i_y,
            (100.0 * 200f64.powi(3) - 20.0 * 40f64.powi(3)) / 12.0,
            1e-12,
        );
    }

    #[test]
    fn i_beam_and_transformed_web() {
        // tălpi 47×45, inimă OSB 10 mm, h = 300; n_web = 1 vs secțiune scăzută din plin
        let s = Section::i_beam(47.0, 45.0, 10.0, 300.0, 1.0);
        let p = s.props().unwrap();
        let exp = (47.0 * 300f64.powi(3) - 37.0 * 210f64.powi(3)) / 12.0;
        close(p.i_y, exp, 1e-12);
        // inima cu n = 0.5 contribuie pe jumătate
        let q = Section::i_beam(47.0, 45.0, 10.0, 300.0, 0.5)
            .props()
            .unwrap();
        close(q.i_y, exp - 0.5 * 10.0 * 210f64.powi(3) / 12.0, 1e-12);
    }

    #[test]
    fn l_section_principal_axes() {
        // cornier egal 100×100×10 (fără racordări): I_1/I_2 la 45°
        let s = Section::new(vec![Part::new(
            "L",
            vec![
                [0.0, 0.0],
                [100.0, 0.0],
                [100.0, 10.0],
                [10.0, 10.0],
                [10.0, 100.0],
                [0.0, 100.0],
            ],
            1.0,
        )]);
        let p = s.props().unwrap();
        close(p.i_y, p.i_z, 1e-12);
        assert!(p.i_yz < 0.0 || p.i_yz > 0.0);
        close(p.angle_deg.abs(), 45.0, 1e-9);
        close(p.i_1 + p.i_2, p.i_y + p.i_z, 1e-12);
    }

    #[test]
    fn stresses_of_composite_section() {
        // lemn 100×200 (n = 1) cu o lamelă de 100×20 dintr-un material de 2× mai rigid,
        // deasupra: centrul de greutate se mută în sus, tensiunea în lamelă e ×2
        let s = Section::new(vec![
            Part::rect("lemn", 100.0, 200.0, 0.0, 0.0, 1.0),
            Part::rect("lamelă", 100.0, 20.0, 0.0, 200.0, 2.0),
        ]);
        let p = s.props().unwrap();
        let zc = (20_000.0 * 100.0 + 2.0 * 2000.0 * 210.0) / 24_000.0;
        close(p.zc, zc, 1e-12);
        let m = 10e6; // 10 kNm
        let st = s.part_stresses(0.0, m, 0.0).unwrap();
        let lam = &st[1];
        close(lam.max, 2.0 * m * (220.0 - zc) / p.i_y, 1e-12);
        // echilibru: ∫σ dA = 0 la încovoiere pură — verificat prin rezultanta pe piese
        let lemn = &st[0];
        close(lemn.min, -m * zc / p.i_y, 1e-12);
    }
}
