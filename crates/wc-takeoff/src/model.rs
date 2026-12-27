//! Modelul de export: surse (elemente din proiect), cu piesele, plăcile și feroneria lor.

use serde::{Deserialize, Serialize};
use wc_common::geom::{add3, scale3, V3};

/// Datele de identificare pentru cartuș și antet.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Info {
    pub project: String,
    pub number: String,
    pub beneficiary: String,
    pub location: String,
    pub phase: String,
    pub company: String,
    pub address: String,
    pub registration: String,
    pub contact: String,
    pub engineer: String,
    pub checker: String,
    pub date: String,
}

/// Plan de tăiere al unui capăt: `n` spre interiorul piesei, `q` un punct din plan [m].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CutPlane {
    pub n: V3,
    pub q: V3,
}

/// O piesă de lemn dreaptă: secțiunea `b` × `h` (pe axele `y`, `z`) și lungimea de debitare.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Part {
    pub name: String,
    /// Grupa („Căpriori”, „Montanți”…)
    pub group: String,
    pub material: String,
    pub b: f64,
    pub h: f64,
    /// Lungimea de debitare (muchia cea mai lungă) [m]
    pub length: f64,
    /// Tăieturile capetelor, în cuvinte
    #[serde(default)]
    pub angles: String,
    /// Centrul secțiunii la începutul piesei [m] și axele ei (x = lungul piesei, y = b, z = h)
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
    #[serde(default)]
    pub cuts: Vec<CutPlane>,
    /// Găurile tijelor care se dau înainte de montaj (buloane, dornuri, șuruburi cu gaură pregătită)
    #[serde(default)]
    pub holes: Vec<PartHole>,
    /// Chertările și crestăturile, ca material scos
    #[serde(default)]
    pub notches: Vec<PartNotch>,
}

/// Fața piesei din care se dă gaura: `Y` = prin lățimea b (se vede în vederea laterală), `Z` = prin
/// înălțimea h (se vede de sus).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HoleAxis {
    Y,
    Z,
}

/// O gaură, în axele piesei: `x` de la începutul ei, `y` și `z` de la axa secțiunii [mm].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartHole {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub axis: HoleAxis,
    pub d: f64,
}

/// Material scos din piesă pe toată lățimea ei: conturul în planul x–z al piesei [mm], cu `x` de la
/// începutul ei și `z` de la axa secțiunii.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartNotch {
    pub outline: Vec<[f64; 2]>,
    /// „crestătură 30”
    #[serde(default)]
    pub note: String,
}

impl Part {
    /// Colțurile paralelipipedului netăiat: 0–3 la început, 4–7 la sfârșit.
    pub fn corners(&self) -> [V3; 8] {
        let (b, h) = (self.b / 2000.0, self.h / 2000.0);
        let c = |t: f64, y: f64, z: f64| {
            add3(
                add3(self.o, scale3(self.x, t)),
                add3(scale3(self.y, y), scale3(self.z, z)),
            )
        };
        let l = self.length;
        [
            c(0.0, -b, -h),
            c(0.0, b, -h),
            c(0.0, b, h),
            c(0.0, -b, h),
            c(l, -b, -h),
            c(l, b, -h),
            c(l, b, h),
            c(l, -b, h),
        ]
    }

    /// Volumul net de debitat [m³] (fără scăderea tăieturilor înclinate)
    pub fn volume(&self) -> f64 {
        self.b * self.h * 1e-6 * self.length
    }

    /// Amprenta prelucrărilor (găuri, crestături), la milimetru: două piese cu aceeași secțiune și
    /// lungime, dar găurite altfel, nu pot purta aceeași marcă.
    pub fn work(&self) -> String {
        let mut w: Vec<String> = self
            .holes
            .iter()
            .map(|h| format!("g{:?}{:.0}/{:.0}/{:.0}/{:.0}", h.axis, h.d, h.x, h.y, h.z))
            .chain(self.notches.iter().map(|n| {
                let pts: Vec<String> = n
                    .outline
                    .iter()
                    .map(|p| format!("{:.0},{:.0}", p[0], p[1]))
                    .collect();
                format!("c{}", pts.join(";"))
            }))
            .collect();
        w.sort();
        w.join(" ")
    }

    /// Lungimea rotunjită în sus la centimetru, ca în lista de debitare [m]
    pub fn cut_length(&self) -> f64 {
        round_up_cm(self.length)
    }
}

pub fn round_up_cm(l: f64) -> f64 {
    (l * 100.0 - 1e-6).ceil() / 100.0
}

/// Plăci de diafragmă / podină, ca suprafață.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanelArea {
    /// „OSB/3 12 mm”
    pub name: String,
    pub area: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HardwareKind {
    Connector,
    Plate,
    Fastener,
    Anchor,
}

impl HardwareKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Connector => "Conectori",
            Self::Plate => "Plăci și plăcuțe",
            Self::Fastener => "Tije (cuie, șuruburi, buloane)",
            Self::Anchor => "Ancore în beton",
        }
    }
}

/// Feronerie: `count` bucăți pentru o bucată din sursă.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hardware {
    pub kind: HardwareKind,
    pub name: String,
    pub count: f64,
    /// Masa unei bucăți [kg], dacă se știe
    #[serde(default)]
    pub mass: Option<f64>,
    /// Unde se folosește
    #[serde(default)]
    pub place: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    pub id: String,
    pub name: String,
    /// „structure”, „roof”, „truss”, „wall”, „floor”, „beam”, „joint”
    pub kind: String,
    /// Câte bucăți identice (ferme, pereți, îmbinări)
    pub count: u32,
    /// Nivelul clădirii (gol = fără nivel) și cota lui [m]
    #[serde(default)]
    pub storey: String,
    #[serde(default)]
    pub elevation: f64,
    #[serde(default)]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub panels: Vec<PanelArea>,
    #[serde(default)]
    pub hardware: Vec<Hardware>,
    #[serde(default)]
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportModel {
    pub info: Info,
    pub sources: Vec<Source>,
    /// Pierderi la debitare [%], la volumul de comandat
    pub waste: f64,
}
