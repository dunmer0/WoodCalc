//! Datele de intrare și rezultatele calculului unui ansamblu de plăci și piese de lemn.

use crate::geometry::P2;
use crate::rest::Contact;
use crate::shoe::{Anchors, Hole3, Plate3, PlateItem};
use serde::{Deserialize, Serialize};
use wc_common::{CheckResult, LoadDuration, ServiceClass};
use wc_connections::fastener::Fastener;
use wc_materials::StrengthClass;

use super::*;

pub(super) fn default_weld() -> f64 {
    4.0
}

fn default_length() -> f64 {
    600.0
}

/// O placă plană: fața din mijloc e planul (origine, u, v); conturul în coordonatele (u, v).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmPlate {
    pub name: String,
    pub t: f64,
    pub origin: V3,
    pub u: V3,
    pub v: V3,
    pub outline: Vec<P2>,
    /// Placa pe care e sudată (lipsă = placă-rădăcină)
    #[serde(default)]
    pub parent: Option<usize>,
    /// Grosimea sudurii de colț a [mm] (cordon pe ambele fețe la plăcile perpendiculare)
    #[serde(default = "default_weld")]
    pub weld_a: f64,
}

/// O piesă de lemn: capătul (centrul feței de capăt) în `origin`, axa `axis` dinspre nod spre
/// piesă, înălțimea h în direcția `up`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmMember {
    pub name: String,
    pub material: StrengthClass,
    pub b: f64,
    pub h: f64,
    pub origin: V3,
    pub axis: V3,
    pub up: V3,
    /// Lungimea desenată [mm]
    #[serde(default = "default_length")]
    pub length: f64,
    /// Piesa trece prin nod (fără capăt în nod)
    #[serde(default)]
    pub continuous: bool,
    /// Capătul tăiat oblic: e la `y·end_tan` de origine, pe fibra de la y (în lungul lui `up`)
    #[serde(default, skip_serializing_if = "crate::node::zero")]
    pub end_tan: f64,
}

/// Alcătuirea unui grup de tije față de piesă.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AsmLayout {
    /// Placa pe o față a piesei, o tăietură (holzșuruburi, cuie; buloane cu piuliță)
    Single,
    /// Bulon / dorn prin piesă și prin două plăci, câte una pe fiecare față (două tăieri)
    Through { plate2: usize },
    /// Placa în fanta piesei (două tăieri)
    Slot,
}

/// Un grup de tije între o placă și o piesă; pozițiile în coordonatele plăcii.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmGroup {
    pub plate: usize,
    pub member: usize,
    pub fastener: Fastener,
    pub layout: AsmLayout,
    pub points: Vec<P2>,
    /// Găuri decalate (plăcuță perforată): distanța dintre tije după elipsa a1, a2, nu separat pe
    /// rând și între rânduri
    #[serde(default)]
    pub staggered: bool,
}

/// Capătul piesei apasă pe placă (contact doar la compresiune).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AsmContact {
    pub member: usize,
    pub plate: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblySpec {
    pub plates: Vec<AsmPlate>,
    pub members: Vec<AsmMember>,
    #[serde(default)]
    pub groups: Vec<AsmGroup>,
    #[serde(default)]
    pub contacts: Vec<AsmContact>,
    /// Ancorele, sub placa `anchor_plate` (pozițiile în coordonatele ei); normala plăcii arată
    /// dinspre beton spre piesă
    #[serde(default)]
    pub anchors: Option<Anchors>,
    #[serde(default)]
    pub anchor_plate: usize,
    #[serde(default = "crate::defaults::fy")]
    pub f_y: f64,
    #[serde(default = "crate::defaults::fu")]
    pub f_u: f64,
    pub service_class: ServiceClass,
    #[serde(default = "wc_common::defaults::yes")]
    pub plastic: bool,
    #[serde(default = "crate::defaults::slip")]
    pub slip_limit: f64,
    /// Plăcile în element finit (shell: membrană + încovoiere), legate prin suduri; altfel
    /// piesa metalică e un corp rigid
    #[serde(default = "wc_common::defaults::yes")]
    pub fe: bool,
    /// Lemnul din zona tijelor în element finit (ortotrop, în plan)
    #[serde(default = "wc_common::defaults::yes")]
    pub fe_timber: bool,
    /// Piesa-reazem: e ținută fix și preia eforturile neechilibrate; piesa metalică devine
    /// liberă (nod de fermă / șarpantă). Lipsă = piesa metalică e fixă sau stă pe ancore.
    #[serde(default)]
    pub support: Option<usize>,
    /// Grinda care stă pe stâlp (din nod): apăsarea trece prin contact
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<Contact>,
    /// Capetele pieselor așezate pe altă piesă (din nod): ce apasă trece prin contact
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fits: Vec<crate::fit::FitContact>,
    /// Distanța de la nod la capătul fiecărei piese [mm], pentru `fits`
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fit_ends: Vec<f64>,
    /// Când se verifică distanțele minime ale tijelor (EC5 Tabel 8.2–8.6)
    #[serde(default)]
    pub spacing: SpacingCheck,
    /// Plăcile FE elastic-perfect plastice (altfel elastice)
    #[serde(default = "wc_common::defaults::yes")]
    pub plate_plastic: bool,
    /// Flambajul local al plăcilor FE (analiză liniară de flambaj)
    #[serde(default = "wc_common::defaults::yes")]
    pub plate_buckling: bool,
    /// Rafinare adaptivă: plăcile cu eroarea estimată (ZZ) peste 15% se recalculează cu ochiul
    /// înjumătățit (de cel mult două ori)
    #[serde(default)]
    pub fe_adaptive: bool,
}

/// Verificarea distanțelor minime: depinde de unghiul forței, deci se face pe fiecare ipoteză.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpacingCheck {
    /// În toate ipotezele
    #[default]
    All,
    /// Doar unde grupul e încărcat semnificativ (tija cea mai solicitată ≥ 10% din Fv,Rd)
    Loaded,
    /// Nu se verifică (le verifică inginerul)
    Off,
}

/// Rețeaua FE a unei piese de lemn, pentru desen (nodurile în planul de mijloc).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimberMesh3 {
    pub member: usize,
    pub nodes: Vec<V3>,
    pub tris: Vec<[usize; 3]>,
    pub normal: V3,
    pub t: f64,
}

/// Eforturile pe care o piesă le transmite nodului, în capătul ei: N în lungul axei (< 0
/// compresiune), V după `up`, Vb după b = axa × up, M în jurul lui b, Mb în jurul lui up
/// [kN, kNm].
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct AsmForces {
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub v: f64,
    #[serde(default)]
    pub vb: f64,
    #[serde(default)]
    pub m: f64,
    #[serde(default)]
    pub mb: f64,
    /// Apăsarea prin contact (vezi [`crate::MemberForces::p`]) [kN]
    #[serde(default, skip_serializing_if = "crate::node::zero")]
    pub p: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmCase {
    pub name: String,
    pub duration: LoadDuration,
    pub forces: Vec<AsmForces>,
}

/// Rezultatul unei tije [kN].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmFastenerResult {
    pub group: usize,
    pub f_lat: f64,
    pub f_ax: f64,
    pub rd: f64,
    pub alpha: f64,
    pub utilization: f64,
    pub plastic: bool,
}

/// Ce rămâne din calculul FE al oțelului într-o ipoteză după ce deplasările ei nu mai sunt
/// ținute: destul pentru alegerea ipotezelor de flambaj, pentru iterația plastică și pentru
/// rafinarea rețelei, fără să se mai scoată o dată tensiunile.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct FeDigest {
    /// Oțelul a fost calculat în element finit în această ipoteză
    pub ran: bool,
    /// φ maxim (Ilyushin) în afara găurilor, respectiv pe toată placa
    pub phi_free: f64,
    pub phi_any: f64,
    /// Pe fiecare placă: eroarea ZZ și von Mises maxim netezit
    pub zz: Vec<(f64, f64)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AsmCaseResult {
    pub name: String,
    pub duration: LoadDuration,
    pub groups: Vec<(String, Vec<CheckResult>)>,
    pub fasteners: Vec<AsmFastenerResult>,
    /// Reacțiunea totală pe plăcile-rădăcină: Fx, Fy, Fz [kN], Mx, My, Mz [kNm] (în origine)
    pub reaction: [f64; 6],
    /// Presiunea pe beton în punctele ariei efective [N/mm²] (pentru desen)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bearing: Vec<(P2, f64)>,
    pub converged: bool,
    pub mechanism: bool,
    pub utilization: f64,
    /// Tensiunea von Mises pe triunghiurile fiecărei plăci (FE) [N/mm²]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_vm: Vec<Vec<f64>>,
    /// Utilizarea lemnului pe triunghiurile fiecărei rețele (în ordinea `timber` din raport)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timber_util: Vec<Vec<f64>>,
    /// Deplasările nodurilor plăcilor FE [mm] (pentru forma deformată)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_u: Vec<Vec<V3>>,
    /// Mișcarea fiecărei piese de lemn: translația [mm] și rotirea [rad] în capătul ei
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub member_q: Vec<[f64; 6]>,
    /// Deplasările FE ale oțelului (interne, pentru iterația plastică)
    #[serde(skip)]
    pub(crate) fe_u: Vec<f64>,
    /// Factorii secanți ai triunghiurilor după curgere (gol = elastic)
    #[serde(skip)]
    pub(crate) fe_ef: Vec<Vec<f64>>,
    /// Mărimile mici rămase din calculul FE al oțelului
    #[serde(skip)]
    pub(crate) fe: FeDigest,
    /// Multiplicatorul critic de flambaj local al plăcilor (LBA), dacă s-a calculat
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha_cr: Option<f64>,
    /// Forma de flambaj (deplasările nodurilor plăcilor, normalizate la 1)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_buckle: Vec<Vec<V3>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblyReport {
    pub plates: Vec<Plate3>,
    pub holes: Vec<Hole3>,
    /// Colțurile cutiei fiecărei piese de lemn
    pub members: Vec<Vec<V3>>,
    /// Cordoanele de sudură (capetele)
    pub welds: Vec<[V3; 2]>,
    pub items: Vec<PlateItem>,
    pub mass: f64,
    pub geometry: Vec<CheckResult>,
    pub cases: Vec<AsmCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
    /// Rețelele FE ale plăcilor (goale pentru plăcile rigide/fixe)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub meshes: Vec<crate::fe::PlateMesh>,
    /// Rețelele FE ale pieselor de lemn
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub timber: Vec<TimberMesh3>,
}
