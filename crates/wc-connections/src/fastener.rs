//! Tijele: cuie, șuruburi pentru lemn, buloane, dornuri.

use serde::{Deserialize, Serialize};

/// Tipul tijei.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FastenerKind {
    /// Cui rotund neted
    NailSmooth,
    /// Cui cu profil (inelar / ancoră), SR EN 14592
    NailRing,
    /// Șurub pentru lemn (holzșurub / șurub autoforant)
    Screw,
    /// Bulon (șurub cu piuliță și șaibe) sau tijă filetată
    Bolt,
    /// Dorn (tijă netedă, gaură la diametru)
    Dowel,
}

impl FastenerKind {
    pub fn label(self) -> &'static str {
        match self {
            FastenerKind::NailSmooth => "cui neted",
            FastenerKind::NailRing => "cui cu profil",
            FastenerKind::Screw => "șurub pentru lemn",
            FastenerKind::Bolt => "bulon",
            FastenerKind::Dowel => "dorn",
        }
    }
    pub fn is_nail(self) -> bool {
        matches!(self, FastenerKind::NailSmooth | FastenerKind::NailRing)
    }
}

/// O tijă. Dimensiunile în mm, rezistențele în N/mm².
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fastener {
    pub kind: FastenerKind,
    /// Diametrul [mm]; la șuruburi diametrul exterior al filetului
    pub d: f64,
    /// Lungimea [mm] (la buloane și dorni nu contează: trec prin toate piesele)
    #[serde(default)]
    pub length: f64,
    /// Rezistența la întindere a oțelului fu [N/mm²]
    pub f_u: f64,
    /// Găuri pregătite (cuie, șuruburi cu d ≤ 6)
    #[serde(default)]
    pub predrilled: bool,
    /// Șuruburi: diametrul interior al filetului d1 [mm] (implicit 0,65·d)
    #[serde(default)]
    pub d_core: Option<f64>,
    /// Șuruburi: lungimea filetată [mm] (implicit 0,6·lungimea)
    #[serde(default)]
    pub thread_length: Option<f64>,
    /// Cuie și șuruburi: diametrul capului [mm] (implicit 2·d)
    #[serde(default)]
    pub head_d: Option<f64>,
    /// Cuie cu profil: fax,k [N/mm²] declarat de producător (implicit valoare orientativă)
    #[serde(default)]
    pub f_ax_k: Option<f64>,
    /// Cuie cu profil: fhead,k [N/mm²] declarat de producător
    #[serde(default)]
    pub f_head_k: Option<f64>,
    /// Buloane: diametrul exterior al șaibei [mm] (implicit 3·d, EC5 10.4.3)
    #[serde(default)]
    pub washer_d: Option<f64>,
    /// Șuruburi din ETA: My,k declarat [Nm] (înlocuiește 0,3·fu·d_ef^2,6)
    #[serde(default)]
    pub m_y_k_nm: Option<f64>,
    /// Șuruburi din ETA: capacitatea la întindere a tijei ftens,k [kN]
    #[serde(default)]
    pub f_tens_k_kn: Option<f64>,
    /// Șuruburi din ETA: densitatea asociată ρa a lui fax,k / fhead,k [kg/m³]
    #[serde(default)]
    pub rho_a: Option<f64>,
}

impl Fastener {
    /// Constructor comod pentru teste și valori implicite.
    pub fn new(kind: FastenerKind, d: f64, length: f64, f_u: f64) -> Self {
        Self {
            kind,
            d,
            length,
            f_u,
            predrilled: false,
            d_core: None,
            thread_length: None,
            head_d: None,
            f_ax_k: None,
            f_head_k: None,
            washer_d: None,
            m_y_k_nm: None,
            f_tens_k_kn: None,
            rho_a: None,
        }
    }

    /// Bulon metric de clasa dată (4.6 → fu = 400, 8.8 → 800 …, NP 005 Tabel E.1).
    pub fn bolt(d: f64, f_u: f64) -> Self {
        Self::new(FastenerKind::Bolt, d, 0.0, f_u)
    }

    pub fn d_core(&self) -> f64 {
        self.d_core.unwrap_or(0.65 * self.d)
    }

    /// Diametrul efectiv pentru capacitatea laterală.
    /// Șuruburi: d_ef = 1,1·d1 (EC5 8.7.1(3), filetul în planul de forfecare, acoperitor).
    pub fn d_ef(&self) -> f64 {
        if self.is_eta_screw() {
            // ETA-11/0030: Johansen, portanța și My,k se iau cu diametrul exterior d
            return self.d;
        }
        match self.kind {
            FastenerKind::Screw => (1.1 * self.d_core()).min(self.d),
            _ => self.d,
        }
    }

    /// Șurub cu parametri din ETA (My,k declarat): d_ef = d și portanța din ETA.
    pub fn is_eta_screw(&self) -> bool {
        self.kind == FastenerKind::Screw && self.m_y_k_nm.is_some()
    }

    /// Se aplică regulile de la cuie (fh fără efectul unghiului, Tabel 8.2, kef)?
    /// Cuie cu d ≤ 8 mm (8.3.1.1(5)) și șuruburi cu d_ef ≤ 6 mm (8.7.1(4)).
    pub fn nail_rules(&self) -> bool {
        match self.kind {
            FastenerKind::NailSmooth | FastenerKind::NailRing => self.d <= 8.0,
            FastenerKind::Screw => self.d_ef() <= 6.0,
            FastenerKind::Bolt | FastenerKind::Dowel => false,
        }
    }

    /// Momentul plastic caracteristic My,Rk [Nmm]: EC5 (8.14) cuie rotunde, (8.30) buloane și dorni,
    /// la șuruburi cu d_ef (8.7.1(3)).
    pub fn m_y_rk(&self) -> f64 {
        if let Some(m) = self.m_y_k_nm {
            return m * 1000.0;
        }
        0.3 * self.f_u * self.d_ef().powf(2.6)
    }

    pub fn head_d(&self) -> f64 {
        self.head_d.unwrap_or(2.0 * self.d)
    }

    pub fn washer_d(&self) -> f64 {
        self.washer_d.unwrap_or(3.0 * self.d)
    }

    pub fn thread_length(&self) -> f64 {
        self.thread_length.unwrap_or(0.6 * self.length)
    }

    /// Limita contribuției efectului de frânghie, ca fracțiune din partea Johansen (EC5 8.2.2(2)).
    pub fn rope_limit(&self) -> f64 {
        match self.kind {
            FastenerKind::NailSmooth => 0.15,
            FastenerKind::NailRing => 0.50,
            FastenerKind::Screw => 1.0,
            FastenerKind::Bolt => 0.25,
            FastenerKind::Dowel => 0.0,
        }
    }

    /// Aria secțiunii rezistente la întindere As [mm²] (filet metric cu pas normal) pentru buloane;
    /// aria miezului la șuruburi; aria plină la cuie și dorni.
    pub fn tensile_area(&self) -> f64 {
        use std::f64::consts::PI;
        match self.kind {
            FastenerKind::Bolt => {
                let p = metric_pitch(self.d);
                PI / 4.0 * (self.d - 0.9382 * p).powi(2)
            }
            FastenerKind::Screw => PI / 4.0 * self.d_core().powi(2),
            _ => PI / 4.0 * self.d * self.d,
        }
    }
}

/// Pasul normal al filetului metric (ISO 261) [mm].
pub fn metric_pitch(d: f64) -> f64 {
    const T: [(f64, f64); 10] = [
        (6.0, 1.0),
        (8.0, 1.25),
        (10.0, 1.5),
        (12.0, 1.75),
        (14.0, 2.0),
        (16.0, 2.0),
        (20.0, 2.5),
        (24.0, 3.0),
        (27.0, 3.0),
        (30.0, 3.5),
    ];
    T.iter()
        .find(|(dd, _)| (dd - d).abs() < 0.01)
        .map(|x| x.1)
        .unwrap_or(0.125 * d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tensile_area_m12() {
        // As(M12) = 84,3 mm²
        let a = Fastener::bolt(12.0, 400.0).tensile_area();
        assert!((a - 84.3).abs() < 0.5, "{a}");
        let a = Fastener::bolt(16.0, 400.0).tensile_area();
        assert!((a - 157.0).abs() < 1.0, "{a}");
    }

    #[test]
    fn my_bolt() {
        // My,Rk = 0,3·400·12^2,6 = 76 745 Nmm
        let m = Fastener::bolt(12.0, 400.0).m_y_rk();
        assert!((m - 0.3 * 400.0 * 12f64.powf(2.6)).abs() < 1e-6);
        assert!((m - 76_745.0).abs() < 50.0, "{m}");
    }
}
