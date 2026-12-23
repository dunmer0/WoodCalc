//! Zăpada pe acoperiș, CR 1-1-3/2012.
//!
//! s = γIs · μi · Ce · Ct · sk   (4.1)
//!
//! - sk: valoarea caracteristică a încărcării din zăpadă pe sol [kN/m²], dată de utilizator
//! - γIs: factorul de importanță-expunere (Tabel 4.2)
//! - Ce: coeficientul de expunere (Tabel 4.3), Ct: coeficientul termic (4.1(15), implicit 1,0)
//! - μ1, μ2: coeficienții de formă (Tabel 5.1); s se dă pe proiecția orizontală a acoperișului

use serde::{Deserialize, Serialize};

/// Clasa de importanță-expunere a construcției (P100-1 / CR 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImportanceClass {
    I,
    II,
    III,
    IV,
}

impl ImportanceClass {
    /// γIs, CR 1-1-3/2012 Tabel 4.2
    pub fn gamma_is(self) -> f64 {
        match self {
            ImportanceClass::I => 1.15,
            ImportanceClass::II => 1.10,
            ImportanceClass::III | ImportanceClass::IV => 1.0,
        }
    }
}

/// Condițiile de expunere ale amplasamentului, CR 1-1-3/2012 Tabel 4.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExposureCondition {
    /// Expunere completă (teren deschis, fără adăpost)
    Complete,
    /// Expunere normală
    Normal,
    /// Expunere redusă (construcție adăpostită de clădiri sau arbori mai înalți)
    Reduced,
}

impl ExposureCondition {
    pub fn c_e(self) -> f64 {
        match self {
            ExposureCondition::Complete => 0.8,
            ExposureCondition::Normal => 1.0,
            ExposureCondition::Reduced => 1.2,
        }
    }
}

/// Datele de amplasament pentru zăpadă (la nivel de proiect).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SnowSite {
    /// sk – încărcarea caracteristică din zăpadă pe sol [kN/m²]
    pub s_k: f64,
    pub importance: ImportanceClass,
    pub exposure: ExposureCondition,
    /// Ct (1,0 în afara cazurilor speciale aprobate, 4.1(15))
    #[serde(default = "wc_common::defaults::one")]
    pub c_t: f64,
    /// Există parazăpezi / atic / obstacole care împiedică alunecarea zăpezii:
    /// coeficienții de formă nu se iau mai mici de 0,8 (5.1(2), 5.2(3))
    #[serde(default)]
    pub snow_guards: bool,
}

impl SnowSite {
    /// γIs · Ce · Ct · sk (fără coeficientul de formă) [kN/m²]
    pub fn base(&self) -> f64 {
        self.importance.gamma_is() * self.exposure.c_e() * self.c_t * self.s_k
    }

    /// s = γIs · μ · Ce · Ct · sk [kN/m², pe proiecție orizontală]
    pub fn roof_load(&self, mu: f64) -> f64 {
        mu * self.base()
    }
}

/// Greutatea specifică a zăpezii folosită la zăpada atârnată [kN/m³] (CR 1-1-3 / EN 1991-1-3, 6.3)
pub const SNOW_WEIGHT_EAVE: f64 = 3.0;

/// Zăpada atârnată pe marginea acoperișului, CR 1-1-3/2012 6.3 (= SR EN 1991-1-3 6.3):
/// se = k·s²/γ [kN/m de streașină], cu γ = 3 kN/m³, d = s/γ (grosimea stratului) și
/// k = 3/d, dar cel mult d·γ. `s` = încărcarea din zăpadă pe acoperiș pentru cazul cel mai
/// defavorabil fără aglomerare [kN/m²].
pub fn eave_overhang(s: f64) -> f64 {
    if s <= 0.0 {
        return 0.0;
    }
    let g = SNOW_WEIGHT_EAVE;
    let d = s / g;
    let k = (3.0 / d).min(d * g);
    k * s * s / g
}

/// μ1, CR 1-1-3/2012 Tabel 5.1 (acoperiș cu una sau două pante).
pub fn mu1(alpha_deg: f64, snow_guards: bool) -> f64 {
    let a = alpha_deg.abs();
    let mu = if a <= 30.0 {
        0.8
    } else if a < 60.0 {
        0.8 * (60.0 - a) / 30.0
    } else {
        0.0
    };
    if snow_guards {
        mu.max(0.8)
    } else {
        mu
    }
}

/// μ2, CR 1-1-3/2012 Tabel 5.1 (acoperișuri cu mai multe deschideri, zona dolie);
/// α este media pantelor adiacente.
pub fn mu2(alpha_deg: f64) -> f64 {
    let a = alpha_deg.abs();
    if a <= 30.0 {
        0.8 + 0.8 * a / 30.0
    } else {
        1.6
    }
}

/// Greutatea specifică a zăpezii la aglomerarea lângă obstacole [kN/m³] (CR 1-1-3 5.5, 6.1)
pub const SNOW_WEIGHT_DRIFT: f64 = 2.0;

/// Ce stă lângă acoperișul mai jos.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SnowObstacle {
    /// Construcție mai înaltă (CR 1-1-3 5.5): lățimea ei b1 [m] și panta acoperișului ei spre
    /// acoperișul mai jos [°]
    Building { b1: f64, slope_deg: f64 },
    /// Parapet, atic, coș sau alt obstacol (CR 1-1-3 6.1)
    Parapet,
}

/// Aglomerarea de lângă un obstacol: μ scade liniar de la `mu2` (la obstacol) la 0,8 la distanța
/// `l_s`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SnowDrift {
    pub mu_s: f64,
    pub mu_w: f64,
    pub mu2: f64,
    pub l_s: f64,
}

impl SnowDrift {
    /// μ la distanța x de obstacol (0,8 dincolo de l_s)
    pub fn mu_at(&self, x: f64) -> f64 {
        let t = (1.0 - x.max(0.0) / self.l_s).max(0.0);
        0.8 + (self.mu2 - 0.8) * t
    }
}

/// Aglomerarea pe un acoperiș lângă o construcție mai înaltă cu `h` [m] (CR 1-1-3/2012 5.5) sau
/// lângă un parapet înalt de `h` (6.1). `b2` = lățimea acoperișului mai jos, perpendicular pe
/// obstacol [m].
///
/// - l_s = 2h, 5 m ≤ l_s ≤ 15 m;
/// - construcție: μ2 = μs + μw, μw = (b1 + b2)/(2h) ≤ γh/sk, 0,8 ≤ μw ≤ 4,0;
///   μs = 0 la panta de sus ≤ 15° (sau cu parazăpezi); altfel cel mai mare dintre 50% din μ1 al acoperișului de sus (CR
///   5.5(5)) și vârful triunghiului cu jumătate din zăpada apei de sus împrăștiată pe l_s
///   (SR EN 1991-1-3 5.3.6), apa de sus având jumătate din b1;
/// - parapet: μ2 = γh/sk, 0,8 ≤ μ2 ≤ 2,0.
pub fn snow_drift(site: &SnowSite, h: f64, b2: f64, obstacle: SnowObstacle) -> SnowDrift {
    let h = h.max(0.01);
    let l_s = (2.0 * h).clamp(5.0, 15.0);
    let cap = SNOW_WEIGHT_DRIFT * h / site.s_k.max(1e-6);
    match obstacle {
        SnowObstacle::Building { b1, slope_deg } => {
            let mu_w = ((b1.max(0.0) + b2.max(0.0)) / (2.0 * h))
                .min(cap)
                .clamp(0.8, 4.0);
            let mu_s = if slope_deg.abs() <= 15.0 || site.snow_guards {
                0.0
            } else {
                let m = mu1(slope_deg, false);
                (0.5 * m).max(2.0 * 0.5 * m * (0.5 * b1.max(0.0)) / l_s)
            };
            SnowDrift {
                mu_s,
                mu_w,
                mu2: mu_s + mu_w,
                l_s,
            }
        }
        SnowObstacle::Parapet => {
            let mu_w = cap.clamp(0.8, 2.0);
            SnowDrift {
                mu_s: 0.0,
                mu_w,
                mu2: mu_w,
                l_s,
            }
        }
    }
}

/// Forma acoperișului.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RoofShape {
    /// O singură pantă (Fig. 5.2)
    Monopitch { alpha_deg: f64 },
    /// Două pante (Fig. 5.3): α1 apa din stânga, α2 apa din dreapta
    Duopitch { alpha1_deg: f64, alpha2_deg: f64 },
}

/// Cazurile de distribuție a încărcării pentru acoperișul cu două pante (5.2(1), Fig. 5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnowCase {
    /// (i) zăpadă neaglomerată
    Undrifted,
    /// (ii) zăpadă aglomerată, redusă la 0,5 pe apa din stânga
    DriftedLeftHalf,
    /// (iii) zăpadă aglomerată, redusă la 0,5 pe apa din dreapta
    DriftedRightHalf,
}

impl SnowCase {
    pub fn label(self) -> &'static str {
        match self {
            SnowCase::Undrifted => "(i) neaglomerată",
            SnowCase::DriftedLeftHalf => "(ii) aglomerată, 0,5 pe apa stângă",
            SnowCase::DriftedRightHalf => "(iii) aglomerată, 0,5 pe apa dreaptă",
        }
    }
}

/// Încărcarea pe fiecare apă pentru un caz de distribuție.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SnowCaseLoad {
    pub case: SnowCase,
    pub label: &'static str,
    /// Coeficientul de formă pe apa stângă (sau singura apă)
    pub mu_left: f64,
    /// Coeficientul de formă pe apa dreaptă (`None` la o singură pantă)
    pub mu_right: Option<f64>,
    /// s pe apa stângă [kN/m², proiecție orizontală]
    pub s_left: f64,
    pub s_right: Option<f64>,
}

/// Toate cazurile de încărcare din zăpadă pentru un acoperiș.
pub fn roof_snow(site: &SnowSite, roof: RoofShape) -> Vec<SnowCaseLoad> {
    match roof {
        RoofShape::Monopitch { alpha_deg } => {
            let mu = mu1(alpha_deg, site.snow_guards);
            vec![SnowCaseLoad {
                case: SnowCase::Undrifted,
                label: SnowCase::Undrifted.label(),
                mu_left: mu,
                mu_right: None,
                s_left: site.roof_load(mu),
                s_right: None,
            }]
        }
        RoofShape::Duopitch {
            alpha1_deg,
            alpha2_deg,
        } => {
            let m1 = mu1(alpha1_deg, site.snow_guards);
            let m2 = mu1(alpha2_deg, site.snow_guards);
            [
                (SnowCase::Undrifted, m1, m2),
                (SnowCase::DriftedLeftHalf, 0.5 * m1, m2),
                (SnowCase::DriftedRightHalf, m1, 0.5 * m2),
            ]
            .into_iter()
            .map(|(case, l, r)| SnowCaseLoad {
                case,
                label: case.label(),
                mu_left: l,
                mu_right: Some(r),
                s_left: site.roof_load(l),
                s_right: Some(site.roof_load(r)),
            })
            .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eave_overhang_formula() {
        // s = 1,6: d = 0,533 m, k = min(5,63; 1,6) = 1,6 → se = 1,6·2,56/3
        assert!((eave_overhang(1.6) - 1.6 * 2.56 / 3.0).abs() < 1e-12);
        // s = 6 (zăpadă mare): d = 2, k = min(1,5; 6) = 1,5 → se = 1,5·36/3 = 18
        assert!((eave_overhang(6.0) - 18.0).abs() < 1e-12);
        assert_eq!(eave_overhang(0.0), 0.0);
    }

    fn site() -> SnowSite {
        SnowSite {
            s_k: 2.0,
            importance: ImportanceClass::III,
            exposure: ExposureCondition::Normal,
            c_t: 1.0,
            snow_guards: false,
        }
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-12, "{a} != {b}");
    }

    #[test]
    fn mu1_table() {
        close(mu1(0.0, false), 0.8);
        close(mu1(30.0, false), 0.8);
        close(mu1(45.0, false), 0.4);
        close(mu1(35.0, false), 0.8 * 25.0 / 30.0);
        close(mu1(60.0, false), 0.0);
        close(mu1(70.0, false), 0.0);
        // cu parazăpezi nu scade sub 0,8
        close(mu1(45.0, true), 0.8);
    }

    #[test]
    fn mu2_table() {
        close(mu2(0.0), 0.8);
        close(mu2(15.0), 1.2);
        close(mu2(30.0), 1.6);
        close(mu2(40.0), 1.6);
    }

    #[test]
    fn factors() {
        close(ImportanceClass::I.gamma_is(), 1.15);
        close(ImportanceClass::II.gamma_is(), 1.10);
        close(ExposureCondition::Complete.c_e(), 0.8);
        close(ExposureCondition::Reduced.c_e(), 1.2);
        // s = 1,10 · 0,8 · 1,2 · 1,0 · 2,0 = 2,112
        let s = SnowSite {
            importance: ImportanceClass::II,
            exposure: ExposureCondition::Reduced,
            ..site()
        };
        close(s.roof_load(0.8), 2.112);
    }

    #[test]
    fn drift_next_to_taller_building() {
        // exemplu publicat (Dlubal, SR EN 1991-1-3 5.3.6): b1 = 10, b2 = 5, h = 3, sk = 0,85:
        // μw = 2,5, μs = 0,67 (panta > 15°), l_s = 6 m
        let st = SnowSite {
            s_k: 0.85,
            ..site()
        };
        let b = |slope_deg| SnowObstacle::Building {
            b1: 10.0,
            slope_deg,
        };
        let d = snow_drift(&st, 3.0, 5.0, b(30.0));
        close(d.mu_w, 2.5);
        assert!((d.mu_s - 0.8 * 5.0 / 6.0).abs() < 1e-12, "{}", d.mu_s);
        close(d.l_s, 6.0);
        close(d.mu_at(0.0), d.mu2);
        close(d.mu_at(6.0), 0.8);
        close(d.mu_at(3.0), 0.5 * (d.mu2 + 0.8));
        // fără alunecare la pante mici; limitele lui μw și l_s
        close(snow_drift(&st, 3.0, 5.0, b(10.0)).mu_s, 0.0);
        let lo = snow_drift(&site(), 0.5, 5.0, b(0.0)); // γh/sk = 0,5 → 0,8
        close(lo.mu2, 0.8);
        close(lo.l_s, 5.0);
        close(snow_drift(&site(), 10.0, 200.0, b(0.0)).mu_w, 4.0);
        // parapet: γh/sk = 1 la h = 1 m, sk = 2; cel mult 2
        close(
            snow_drift(&site(), 1.0, 5.0, SnowObstacle::Parapet).mu2,
            1.0,
        );
        close(
            snow_drift(&site(), 5.0, 5.0, SnowObstacle::Parapet).mu2,
            2.0,
        );
    }

    #[test]
    fn duopitch_cases() {
        let c = roof_snow(
            &site(),
            RoofShape::Duopitch {
                alpha1_deg: 20.0,
                alpha2_deg: 45.0,
            },
        );
        assert_eq!(c.len(), 3);
        close(c[0].s_left, 1.6);
        close(c[0].s_right.unwrap(), 0.8);
        close(c[1].s_left, 0.8);
        close(c[1].s_right.unwrap(), 0.8);
        close(c[2].s_left, 1.6);
        close(c[2].s_right.unwrap(), 0.4);
    }

    #[test]
    fn json() {
        let s: SnowSite =
            serde_json::from_str(r#"{"s_k":1.5,"importance":"II","exposure":"normal"}"#).unwrap();
        close(s.c_t, 1.0);
        assert!(!s.snow_guards);
    }
}
