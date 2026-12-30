//! Tălpi de fundație sub structuri de lemn: presiunea pe teren din reacțiunile calculate, cu
//! metoda presiunilor convenționale (NP 112-2014, I.6.1.4), pentru tălpi izolate (dreptunghiulare) și continue
//! (pe metru de lungime).
//!
//! Ce se verifică, la fiecare ipoteză de calcul:
//! - presiunea medie `p_ef ≤ p_conv` și presiunea maximă `p_ef,max ≤ 1,2·p_conv` (excentricitate pe
//!   o direcție) sau `1,4·p_conv` (pe două); în gruparea seismică limitele cresc cu 0,2·p_conv (tabelul I.5);
//! - excentricitatea rezultantei: `(e_x/B)² + (e_y/L)² ≤ 1/9` (I.14a);
//! - aria comprimată (I.6.1.1 (3)): toată talpa în gruparea fundamentală; în cea seismică peste
//!   75% din talpă, iar aria efectivă `A' = (B − 2e_x)·(L − 2e_y)` peste 50%;
//! - lunecarea pe talpă: `H ≤ μ·N/γ_μ` (I.23, I.24, fără împingerea pământului de pe fețe);
//!   γ_R;h = 1,0 (SR EN 1997-1/NB tabelul A.5 (RO)), iar γ_μ e 1,0 pentru μ din Anexa G și 1,25
//!   (setul M2, pe tan δ) când μ e o valoare caracteristică din încercări;
//! - ridicarea: forța în sus, cu permanentele stabilizatoare luate cu 0,9, cel mult 0,9 ×
//!   greutatea fundației (γ_G;stb = 0,9, SR EN 1997-1/NB tabelul A.15 (RO)).
//!
//! Presiunea maximă se calculează pe distribuția liniară fără întinderi (terenul nu trage de
//! talpă): formulele închise cât timp rezultanta e în sâmburele central sau excentricitatea e pe
//! o singură direcție, altfel numeric. Greutatea fundației intră cu 1,35 sau 1,0, care e mai
//! defavorabil la fiecare verificare.
//!
//! Unități: m, kN, kNm, kPa.

use serde::{Deserialize, Serialize};
use wc_common::{utilization, v, CheckResult};

mod pressure;
pub use pressure::{contact, Contact};
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FootingKind {
    /// Talpă izolată B × L
    #[default]
    Pad,
    /// Talpă continuă de lățime B; forțele sunt pe metru de lungime
    Strip,
}

/// Coeficienții limitelor față de p_conv; se pot schimba dacă studiul geotehnic cere altceva.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Limits {
    /// p_ef / p_conv
    #[serde(default = "one")]
    pub mean: f64,
    /// p_max / p_conv la excentricitate pe o direcție, respectiv pe două
    #[serde(default = "one_way")]
    pub one_way: f64,
    #[serde(default = "two_way")]
    pub two_way: f64,
    /// Cât se adaugă la fiecare în gruparea seismică
    #[serde(default = "seismic_bonus")]
    pub seismic_bonus: f64,
    /// Limita pentru (e_x/B)² + (e_y/L)²
    #[serde(default = "ecc")]
    pub eccentricity: f64,
}

fn one() -> f64 {
    1.0
}
fn one_way() -> f64 {
    1.2
}
fn two_way() -> f64 {
    1.4
}
fn seismic_bonus() -> f64 {
    0.2
}
fn ecc() -> f64 {
    1.0 / 9.0
}
fn gamma_c() -> f64 {
    25.0
}
fn mu() -> f64 {
    0.4
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            mean: one(),
            one_way: one_way(),
            two_way: two_way(),
            seismic_bonus: seismic_bonus(),
            eccentricity: ecc(),
        }
    }
}

/// Talpa de fundație.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Footing {
    #[serde(default)]
    pub kind: FootingKind,
    /// Lățimea pe x și lungimea pe y [m] (la talpa continuă L nu contează)
    pub b: f64,
    #[serde(default = "one")]
    pub l: f64,
    /// Înălțimea blocului de beton [m]
    pub h: f64,
    /// Poziția stâlpului / peretelui față de centrul tălpii [m]
    #[serde(default)]
    pub offset_x: f64,
    #[serde(default)]
    pub offset_y: f64,
    /// Presiunea convențională de calcul, cu corecțiile de lățime și adâncime [kPa]
    pub p_conv: f64,
    /// Coeficientul de frecare talpă–teren
    #[serde(default = "mu")]
    pub mu: f64,
    /// Coeficientul parțial pe frecare: 1,0 când μ e valoare de calcul (NP 112 Anexa G), 1,25
    /// (M2, pe tan δ) când μ e valoare caracteristică
    #[serde(default = "one")]
    pub gamma_mu: f64,
    /// Greutatea specifică a betonului [kN/m³]
    #[serde(default = "gamma_c")]
    pub gamma_c: f64,
    /// Altă greutate permanentă care stă pe talpă (umplutură, pardoseală) [kN; kN/m la continuă]
    #[serde(default)]
    pub extra_weight: f64,
    #[serde(default)]
    pub limits: Limits,
}

impl Footing {
    /// Lungimea de calcul: 1 m la talpa continuă.
    pub fn length(&self) -> f64 {
        match self.kind {
            FootingKind::Pad => self.l,
            FootingKind::Strip => 1.0,
        }
    }
    /// Greutatea caracteristică a tălpii, cu ce stă pe ea [kN sau kN/m].
    pub fn weight(&self) -> f64 {
        self.gamma_c * self.b * self.length() * self.h + self.extra_weight
    }
}

/// O ipoteză: forțele de calcul aduse de structură la fața de sus a tălpii, în poziția stâlpului.
/// La talpa continuă, pe metru.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct FootingCase {
    pub name: String,
    /// Gruparea seismică
    #[serde(default)]
    pub seismic: bool,
    /// Forța verticală, pozitivă în jos [kN]
    #[serde(default)]
    pub n: f64,
    /// Forțele orizontale pe x și pe y [kN]
    #[serde(default)]
    pub hx: f64,
    #[serde(default)]
    pub hy: f64,
    /// Momentele care mută rezultanta spre +x, respectiv spre +y [kNm]
    #[serde(default)]
    pub mx: f64,
    #[serde(default)]
    pub my: f64,
    /// Forța verticală pentru verificarea la ridicare, cu încărcările permanente stabilizatoare
    /// luate cu 0,9 [kN]; fără ea se folosește `n`
    #[serde(default)]
    pub uplift_n: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FootingCaseResult {
    pub name: String,
    pub seismic: bool,
    /// Forța verticală pe teren cu greutatea tălpii (factorul cel mai defavorabil la presiune) [kN]
    pub n_total: f64,
    /// Excentricitățile rezultantei pe talpă [m]
    pub e_x: f64,
    pub e_y: f64,
    /// Presiunea medie și maximă [kPa], partea de talpă care apasă (0…1)
    pub p_mean: f64,
    pub p_max: f64,
    pub active: f64,
    pub checks: Vec<CheckResult>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FootingReport {
    pub title: String,
    /// Greutatea tălpii [kN sau kN/m]
    pub weight: f64,
    pub cases: Vec<FootingCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
}

/// Starea tălpii la o ipoteză, cu greutatea proprie înmulțită cu `g`.
struct State {
    n: f64,
    e_x: f64,
    e_y: f64,
    contact: Contact,
}

fn state(f: &Footing, c: &FootingCase, g: f64) -> State {
    let n = c.n + g * f.weight();
    let strip = f.kind == FootingKind::Strip;
    let mx = c.mx + c.hx * f.h + c.n * f.offset_x;
    let my = if strip {
        0.0
    } else {
        c.my + c.hy * f.h + c.n * f.offset_y
    };
    let (e_x, e_y) = if n > 1e-9 {
        (mx / n, my / n)
    } else {
        (0.0, 0.0)
    };
    State {
        n,
        e_x,
        e_y,
        contact: contact(f.b, f.length(), n, e_x, e_y),
    }
}

/// Aria comprimată a bazei, NP 112 I.6.1.1 (3).
fn compressed_area(f: &Footing, seismic: bool, s: &State, checks: &mut Vec<CheckResult>) {
    let (rx, ry) = (s.e_x.abs() / f.b, s.e_y.abs() / f.length());
    if !seismic {
        // A_c = A cât timp rezultanta e în sâmburele central
        let k = 6.0 * (rx + ry);
        checks.push(CheckResult::new(
            "NP 112 I.6.1.1 (3.1)",
            "Toată talpa apasă pe teren (A_c = A)",
            k,
            vec![
                v("e_x", s.e_x, "m"),
                v("e_y", s.e_y, "m"),
                v("6·e_x/B + 6·e_y/L", k, ""),
                v("limita", 1.0, ""),
                v("A_c/A", s.contact.active * 100.0, "%"),
            ],
        ));
        return;
    }
    // utilizarea se măsoară pe partea de talpă pierdută: 0 la talpa întreagă, 1 la limită
    let reduced = (1.0 - 2.0 * rx).max(0.0) * (1.0 - 2.0 * ry).max(0.0);
    for (title, name, ratio, min) in [
        (
            "Aria comprimată, peste 75% din talpă",
            "A_c/A",
            s.contact.active,
            0.75,
        ),
        (
            "Aria efectivă (redusă), peste 50% din talpă",
            "A'/A",
            reduced,
            0.5,
        ),
    ] {
        checks.push(CheckResult::new(
            "NP 112 I.6.1.1 (3.2)",
            title,
            (1.0 - ratio) / (1.0 - min),
            vec![
                v("e_x", s.e_x, "m"),
                v("e_y", s.e_y, "m"),
                v(name, ratio * 100.0, "%"),
                v("minimum", min * 100.0, "%"),
            ],
        ));
    }
}

/// Verifică talpa la o ipoteză.
pub fn check_case(f: &Footing, c: &FootingCase) -> FootingCaseResult {
    let lim = &f.limits;
    let bonus = if c.seismic { lim.seismic_bonus } else { 0.0 };
    let (b, l) = (f.b, f.length());
    let area = b * l;
    let w = f.weight();
    let mut checks = Vec::new();
    // greutatea tălpii cu 1,35 (apasă mai tare) și cu 1,0 (rezultanta iese mai mult din centru)
    let st = [state(f, c, 1.35), state(f, c, 1.0)];
    let worst = |key: &dyn Fn(&State) -> f64| -> &State {
        if key(&st[0]) >= key(&st[1]) {
            &st[0]
        } else {
            &st[1]
        }
    };
    let heavy = &st[0];

    // ridicarea
    let up = -c.uplift_n.unwrap_or(c.n);
    if up > 0.0 {
        checks.push(CheckResult::new(
            "NP 112 (I.10), SR EN 1997-1/NB tab. A.15 (RO)",
            "Ridicarea: greutatea fundației ține forța în sus",
            utilization(up, 0.9 * w),
            vec![
                v("N↑", up, "kN"),
                v("G_f", w, "kN"),
                v("0,9·G_f", 0.9 * w, "kN"),
            ],
        ));
    }
    if heavy.n > 1e-9 {
        let p_mean = heavy.n / area;
        checks.push(CheckResult::new(
            if c.seismic {
                "NP 112 (I.18)"
            } else {
                "NP 112 (I.17)"
            },
            "Presiunea medie pe teren",
            utilization(p_mean, (lim.mean + bonus) * f.p_conv),
            vec![
                v("N + 1,35·G_f", heavy.n, "kN"),
                v("A", area, "m²"),
                v("p_ef", p_mean, "kPa"),
                v("p_conv", f.p_conv, "kPa"),
                v("limita", (lim.mean + bonus) * f.p_conv, "kPa"),
            ],
        ));
        let pm = worst(&|s| s.contact.p_max);
        let two = pm.e_x.abs() > 1e-6 * b && pm.e_y.abs() > 1e-6 * l;
        let k = if two { lim.two_way } else { lim.one_way } + bonus;
        if pm.e_x.abs() > 1e-6 * b || pm.e_y.abs() > 1e-6 * l {
            checks.push(CheckResult::new(
                match (two, c.seismic) {
                    (false, false) => "NP 112 (I.19)",
                    (false, true) => "NP 112 (I.20)",
                    (true, false) => "NP 112 (I.21)",
                    (true, true) => "NP 112 (I.22)",
                },
                if two {
                    "Presiunea maximă (excentricitate pe două direcții)"
                } else {
                    "Presiunea maximă (excentricitate pe o direcție)"
                },
                utilization(pm.contact.p_max, k * f.p_conv),
                vec![
                    v("N_total", pm.n, "kN"),
                    v("e_x", pm.e_x, "m"),
                    v("e_y", pm.e_y, "m"),
                    v("p_ef,max", pm.contact.p_max, "kPa"),
                    v("zona activă", pm.contact.active * 100.0, "%"),
                    v("limita", k * f.p_conv, "kPa"),
                ],
            ));
        }
    }
    // excentricitatea, cu greutatea tălpii favorabilă
    let light = &st[1];
    if light.n > 1e-9 {
        let e = (light.e_x / b).powi(2) + (light.e_y / l).powi(2);
        if e > 1e-12 {
            checks.push(CheckResult::new(
                "NP 112 (I.14a)",
                "Rezultanta rămâne în zona admisă a tălpii",
                utilization(e, lim.eccentricity),
                vec![
                    v("N + G_f", light.n, "kN"),
                    v("e_x", light.e_x, "m"),
                    v("e_y", light.e_y, "m"),
                    v("(e_x/B)² + (e_y/L)²", e, ""),
                    v("limita", lim.eccentricity, ""),
                ],
            ));
            compressed_area(f, c.seismic, light, &mut checks);
        }
        let h = if f.kind == FootingKind::Strip {
            c.hx.abs()
        } else {
            c.hx.hypot(c.hy)
        };
        if h > 1e-9 {
            checks.push(CheckResult::new(
                "NP 112 (I.23), (I.24)",
                "Lunecarea: frecarea pe teren ține forța orizontală",
                utilization(h, f.mu / f.gamma_mu * light.n),
                vec![
                    v("H", h, "kN"),
                    v("μ", f.mu, ""),
                    v("γ_μ", f.gamma_mu, ""),
                    v("N + G_f", light.n, "kN"),
                    v("μ·N/γ_μ", f.mu / f.gamma_mu * light.n, "kN"),
                ],
            ));
        }
    }
    let shown = worst(&|s| s.contact.p_max);
    let utilization = checks.iter().map(|k| k.utilization).fold(0.0, f64::max);
    FootingCaseResult {
        name: c.name.clone(),
        seismic: c.seismic,
        n_total: heavy.n,
        e_x: shown.e_x,
        e_y: shown.e_y,
        p_mean: (heavy.n / area).max(0.0),
        p_max: shown.contact.p_max,
        active: shown.contact.active,
        checks,
        utilization,
    }
}

/// Verifică talpa la toate ipotezele.
pub fn check_footing(f: &Footing, cases: &[FootingCase]) -> FootingReport {
    let mut notes = Vec::new();
    if !(f.b > 0.0 && f.length() > 0.0 && f.h > 0.0 && f.p_conv > 0.0 && f.gamma_mu > 0.0) {
        notes.push("Dimensiunile tălpii, p_conv și γ_μ trebuie să fie pozitive.".into());
        return FootingReport {
            title: String::new(),
            weight: 0.0,
            cases: vec![],
            governing: None,
            max_utilization: f64::INFINITY,
            notes,
        };
    }
    let out: Vec<FootingCaseResult> = cases.iter().map(|c| check_case(f, c)).collect();
    let governing = wc_common::math::argmax_by(&out, |c| wc_common::math::rank_key(c.utilization));
    notes.push(
        "p_conv este valoarea de calcul din studiul geotehnic, cu corecțiile de lățime și de adâncime (NP 112 Anexa D) deja aplicate."
            .into(),
    );
    notes.push(
        "Metoda presiunilor convenționale e admisă la proiectarea finală numai pentru construcții obișnuite, nesensibile la tasări diferențiale și fără restricții de deformații, pe teren favorabil (NP 112 tabelul I.4); altfel fundația se calculează cu metoda directă."
            .into(),
    );
    notes.push(
        "Nu se verifică aici: tasările, capacitatea portantă pe parametrii de forfecare ai terenului, armarea sau înălțimea minimă a blocului de beton simplu (NP 112 tabelul II.4)."
            .into(),
    );
    FootingReport {
        title: match f.kind {
            FootingKind::Pad => format!("Talpă izolată {:.2} × {:.2} × {:.2} m", f.b, f.l, f.h),
            FootingKind::Strip => format!("Talpă continuă B = {:.2} m, H = {:.2} m", f.b, f.h),
        },
        weight: f.weight(),
        max_utilization: out.iter().map(|c| c.utilization).fold(0.0, f64::max),
        cases: out,
        governing,
        notes,
    }
}

/// Cea mai mică lățime B (din 5 în 5 cm, până la `b_max`) la care talpa trece; la talpa izolată
/// L crește odată cu B, păstrând raportul L/B. `None` dacă nici `b_max` nu ajunge.
pub fn size_footing(f: &Footing, cases: &[FootingCase], b_max: f64) -> Option<Footing> {
    let ratio = if f.b > 0.0 { f.l / f.b } else { 1.0 };
    let mut k = 4;
    loop {
        let b = k as f64 * 0.05;
        if b > b_max + 1e-9 {
            return None;
        }
        let mut t = f.clone();
        t.b = b;
        if f.kind == FootingKind::Pad {
            t.l = ((b * ratio) / 0.05).round() * 0.05;
        }
        if check_footing(&t, cases).max_utilization <= 1.0 + 1e-9 {
            return Some(t);
        }
        k += 1;
    }
}
