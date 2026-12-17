//! Unități de măsură cu verificare la compilare (crate-ul `uom`).
//!
//! În calcule se folosesc doar mărimi tipizate. La granița cu exteriorul
//! (JSON, Tauri, interfață) valorile sunt numere simple în unitățile
//! inginerești ale proiectului, prin modulele `serde_*` de mai jos:
//!
//! | mărime            | unitate la graniță |
//! |-------------------|--------------------|
//! | forță             | kN                 |
//! | moment            | kNm                |
//! | încărcare liniară | kN/m               |
//! | lungime de calcul | m                  |
//! | dimensiuni secțiune, săgeți | mm       |
//! | tensiuni, module  | N/mm²              |
//! | arie, moment de inerție | mm², mm⁴     |
//! | densitate         | kg/m³              |

use uom::si::energy::kilojoule;
use uom::si::force::kilonewton;
use uom::si::length::{meter, millimeter};
use uom::si::mass_density::kilogram_per_cubic_meter;
use uom::si::pressure::newton_per_square_millimeter;
use uom::si::{Quantity, ISQ, SI};
use uom::typenum::{N2, P1, P2, P3, P4, Z0};

pub use uom::si::f64::{Area, Force, Length, MassDensity, Pressure, Ratio};

type Q<L, M, T> = Quantity<ISQ<L, M, T, Z0, Z0, Z0, Z0>, SI<f64>, f64>;

/// Moment încovoietor (Force × Length).
pub type Moment = Q<P2, P1, N2>;
/// Încărcare uniform distribuită pe lungime (Force / Length).
pub type LineLoad = Q<Z0, P1, N2>;
/// Modul de rezistență W (Length³).
pub type SectionModulus = Q<P3, Z0, Z0>;
/// Moment de inerție al secțiunii I (Length⁴).
pub type SecondMoment = Q<P4, Z0, Z0>;

// ---- constructori ----

pub fn kn(x: f64) -> Force {
    Force::new::<kilonewton>(x)
}
/// 1 kJ = 1 kN·m
pub fn knm(x: f64) -> Moment {
    Moment::new::<kilojoule>(x)
}
pub fn kn_per_m(x: f64) -> LineLoad {
    kn(x) / m(1.0)
}
pub fn m(x: f64) -> Length {
    Length::new::<meter>(x)
}
pub fn mm(x: f64) -> Length {
    Length::new::<millimeter>(x)
}
pub fn mm2(x: f64) -> Area {
    mm(x) * mm(1.0)
}
pub fn mm4(x: f64) -> SecondMoment {
    mm(x) * mm(1.0) * mm(1.0) * mm(1.0)
}
pub fn n_mm2(x: f64) -> Pressure {
    Pressure::new::<newton_per_square_millimeter>(x)
}
pub fn kg_m3(x: f64) -> MassDensity {
    MassDensity::new::<kilogram_per_cubic_meter>(x)
}

// ---- citire în unitățile proiectului ----

pub fn in_kn(x: Force) -> f64 {
    x.get::<kilonewton>()
}
pub fn in_knm(x: Moment) -> f64 {
    x.get::<kilojoule>()
}
pub fn in_kn_per_m(x: LineLoad) -> f64 {
    in_kn(x * m(1.0))
}
pub fn in_m(x: Length) -> f64 {
    x.get::<meter>()
}
pub fn in_mm(x: Length) -> f64 {
    x.get::<millimeter>()
}
pub fn in_mm2(x: Area) -> f64 {
    in_mm(x / mm(1.0))
}
pub fn in_mm3(x: SectionModulus) -> f64 {
    in_mm(x / (mm(1.0) * mm(1.0)))
}
pub fn in_mm4(x: SecondMoment) -> f64 {
    in_mm(x / (mm(1.0) * mm(1.0) * mm(1.0)))
}
pub fn in_n_mm2(x: Pressure) -> f64 {
    x.get::<newton_per_square_millimeter>()
}
pub fn in_kg_m3(x: MassDensity) -> f64 {
    x.get::<kilogram_per_cubic_meter>()
}

/// Valoarea unei mărimi adimensionale (raport).
pub fn ratio(x: Ratio) -> f64 {
    x.value
}

// ---- serde la graniță ----

/// Rotunjește la 12 cifre semnificative, ca să nu apară zgomot de conversie
/// (ex. 100.00000000000001 mm) în JSON.
pub fn clean(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return x;
    }
    format!("{x:.11e}").parse().unwrap_or(x)
}

macro_rules! serde_unit {
    ($name:ident, $opt:ident, $ty:ty, $to:path, $from:path) => {
        #[doc = concat!("serde pentru `", stringify!($ty), "` prin `", stringify!($to), "`")]
        pub mod $name {
            use super::*;
            use serde::{Deserialize, Deserializer, Serializer};

            pub fn serialize<S: Serializer>(v: &$ty, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_f64(clean($to(*v)))
            }
            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<$ty, D::Error> {
                Ok($from(f64::deserialize(d)?))
            }
        }

        #[doc = concat!("serde pentru `Option<", stringify!($ty), ">`")]
        pub mod $opt {
            use super::*;
            use serde::{Deserialize, Deserializer, Serializer};

            pub fn serialize<S: Serializer>(v: &Option<$ty>, s: S) -> Result<S::Ok, S::Error> {
                match v {
                    Some(x) => s.serialize_some(&clean($to(*x))),
                    None => s.serialize_none(),
                }
            }
            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<$ty>, D::Error> {
                Ok(Option::<f64>::deserialize(d)?.map($from))
            }
        }
    };
}

serde_unit!(serde_kn, serde_opt_kn, Force, in_kn, kn);
serde_unit!(serde_knm, serde_opt_knm, Moment, in_knm, knm);
serde_unit!(
    serde_kn_per_m,
    serde_opt_kn_per_m,
    LineLoad,
    in_kn_per_m,
    kn_per_m
);
serde_unit!(serde_m, serde_opt_m, Length, in_m, m);
serde_unit!(serde_mm, serde_opt_mm, Length, in_mm, mm);
serde_unit!(serde_n_mm2, serde_opt_n_mm2, Pressure, in_n_mm2, n_mm2);
serde_unit!(serde_mm2, serde_opt_mm2, Area, in_mm2, mm2);
serde_unit!(serde_mm4, serde_opt_mm4, SecondMoment, in_mm4, mm4);
serde_unit!(serde_kg_m3, serde_opt_kg_m3, MassDensity, in_kg_m3, kg_m3);

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Deserialize, Serialize};

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9 * b.abs().max(1.0), "{a} != {b}");
    }

    #[test]
    fn stress_from_moment_and_modulus() {
        // 8 kNm / (100·200²/6 mm³) = 12 N/mm²
        let w: SectionModulus = mm(100.0) * mm(200.0) * mm(200.0) / 6.0;
        let sigma: Pressure = knm(8.0) / w;
        close(in_n_mm2(sigma), 12.0);
        close(in_mm3(w), 666_666.666_666_7);
    }

    #[test]
    fn line_load_roundtrip() {
        let q = kn_per_m(2.5);
        close(in_kn_per_m(q), 2.5);
        let total: Force = q * m(4.0);
        close(in_kn(total), 10.0);
        let moment: Moment = q * m(4.0) * m(4.0) / 8.0;
        close(in_knm(moment), 5.0);
    }

    #[test]
    fn mixed_lengths() {
        close(in_mm(m(3.0) + mm(250.0)), 3250.0);
        close(ratio(m(3.0) / mm(100.0)), 30.0);
    }

    #[derive(Serialize, Deserialize)]
    struct T {
        #[serde(with = "serde_kn")]
        f: Force,
        #[serde(with = "serde_opt_m", default)]
        l: Option<Length>,
    }

    #[test]
    fn serde_engineering_units() {
        let t = T {
            f: kn(12.5),
            l: Some(mm(3500.0)),
        };
        let s = serde_json::to_string(&t).unwrap();
        assert_eq!(s, r#"{"f":12.5,"l":3.5}"#);
        let back: T = serde_json::from_str(r#"{"f":3}"#).unwrap();
        close(in_kn(back.f), 3.0);
        assert!(back.l.is_none());
    }
}
