//! Datele de intrare și rezultatele calculului unui nod plan cu mai multe piese.

use crate::fe::PlateMesh;
use crate::geometry::P2;
use crate::perforated::{PerforatedInfo, PerforatedPlate};
use crate::rest::PostRest;
use serde::{Deserialize, Serialize};
use wc_common::{CheckResult, LoadDuration, ServiceClass, Value};
use wc_connections::Fastener;
use wc_materials::StrengthClass;

use super::*;

/// Poziția plăcii față de piese.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlatePosition {
    /// O placă în fanta pieselor (două tăieri)
    Slot,
    /// Câte o placă pe fiecare față (două tăieri, lemnul la mijloc)
    OuterBoth,
    /// O singură placă pe o față (o tăietură)
    OuterOne,
    /// Câte o placă pe fiecare față, cu tije separate din fiecare parte (cuie / șuruburi, o
    /// tăietură pe față); fiecare poziție are două tije, una pe fiecare față
    BothFacesSingle,
}

/// Placa metalică de formă oarecare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodePlate {
    pub position: PlatePosition,
    /// Grosimea unei plăci [mm]
    pub t: f64,
    #[serde(default = "crate::defaults::fy")]
    pub f_y: f64,
    #[serde(default = "crate::defaults::fu")]
    pub f_u: f64,
    /// Conturul [mm], coordonate globale. Gol = generat automat în jurul găurilor.
    #[serde(default)]
    pub outline: Vec<P2>,
    /// Distanța de la găuri la marginea conturului generat automat [mm] (0 = 2·d0)
    #[serde(default)]
    pub margin: f64,
    /// Placa în elemente finite (tensiuni von Mises); altfel corp rigid
    #[serde(default)]
    pub fe: bool,
    /// Latura ochiului rețelei [mm] (0 = automat)
    #[serde(default)]
    pub mesh: f64,
    /// Plăcuță perforată din catalog: conturul și pozițiile tijelor vin din găurile ei
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perforated: Option<PerforatedPlate>,
}

/// Cu ce se leagă tijele unei piese.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Link {
    /// De placa metalică
    Plate,
    /// Direct de altă piesă de lemn
    Timber {
        target: usize,
        /// Două tăieri
        #[serde(default)]
        double: bool,
        /// La două tăieri: piesa aceasta e cea centrală (altfel e dublă, pe lateralele țintei)
        #[serde(default)]
        center: bool,
    },
}

/// Grup de tije pe o piesă: `rows` rânduri paralele cu fibrele, câte `per_row` tije.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FastenerGroup {
    pub fastener: Fastener,
    pub link: Link,
    pub rows: usize,
    pub per_row: usize,
    /// a1 (în lungul fibrelor), a2 (între rânduri) [mm]
    pub a1: f64,
    pub a2: f64,
    /// Piese care se termină în nod: distanța de la capăt la prima coloană de tije (a3).
    /// Piese continue: poziția centrului grupului pe axa piesei, față de nod.
    pub a3: f64,
    /// Deplasarea centrului rândurilor față de axa piesei, pe y local [mm]
    #[serde(default)]
    pub offset: f64,
    /// Alcătuirea față de placă pentru acest grup (ex. holzșuruburi din fiecare față lângă tije
    /// filetate care trec prin tot); lipsă = poziția plăcii
    #[serde(default)]
    pub plate_position: Option<PlatePosition>,
    /// Pozițiile tijelor în axele piesei [mm], când nu sunt pe rânduri regulate (găurile unei
    /// plăcuțe perforate); gol = din rânduri și distanțe
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<P2>,
}

/// Cel mult atâtea tije într-un grup. Un grup obișnuit are sub 200; peste limită datele sunt
/// greșite, iar calculul ar ține minute și ar umple memoria.
pub const MAX_GROUP_FASTENERS: usize = 2000;

impl FastenerGroup {
    /// Numărul de tije al grupului.
    pub fn count(&self) -> usize {
        if self.points.is_empty() {
            self.rows.max(1).saturating_mul(self.per_row.max(1))
        } else {
            self.points.len()
        }
    }
}

/// Refuză grupurile cu prea multe tije (vezi [`MAX_GROUP_FASTENERS`]).
pub fn check_group_sizes<'a>(
    groups: impl IntoIterator<Item = &'a FastenerGroup>,
) -> Result<(), String> {
    match groups.into_iter().map(FastenerGroup::count).max() {
        Some(n) if n > MAX_GROUP_FASTENERS => Err(format!(
            "un grup are {n} tije; cel mult {MAX_GROUP_FASTENERS} într-un grup"
        )),
        _ => Ok(()),
    }
}

/// O piesă de lemn din nod.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeMember {
    pub name: String,
    pub material: StrengthClass,
    /// Grosimea (străpunsă de tije) și înălțimea secțiunii [mm]
    pub b: f64,
    pub h: f64,
    /// Bucăți identice la distanța `gap` [mm]; atunci `b` e grosimea uneia ([`crate::plies`])
    #[serde(default = "crate::defaults::one_piece", skip_serializing_if = "single")]
    pub pieces: usize,
    #[serde(default, skip_serializing_if = "zero")]
    pub gap: f64,
    /// Direcția axei, dinspre nod spre piesă [°]
    pub angle_deg: f64,
    /// Piesa trece prin nod (talpă continuă); altfel se termină la `end`
    #[serde(default)]
    pub continuous: bool,
    /// Distanța de la nod la capătul piesei, pe axa ei [mm]
    #[serde(default)]
    pub end: f64,
    /// Capătul tăiat oblic: unghiul feței de capăt față de perpendiculara pe axă [°]; capătul e
    /// la `end + y·tan(unghi)` pe rândul de la y local
    #[serde(default)]
    pub end_cut_deg: f64,
    /// Capătul așezat pe altă piesă: tăiat la fața ei sau chertat în ea ([`crate::fit`]); atunci
    /// `end` și `end_cut_deg` vin din geometrie
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<crate::fit::EndFit>,
    #[serde(default)]
    pub group: Option<FastenerGroup>,
    /// Alte grupuri de tije pe aceeași piesă (alt tip de tijă, altă alcătuire)
    #[serde(default)]
    pub extra_groups: Vec<FastenerGroup>,
}

impl NodeMember {
    /// Toate grupurile de tije ale piesei.
    pub fn groups(&self) -> impl Iterator<Item = &FastenerGroup> {
        self.group.iter().chain(self.extra_groups.iter())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeSpec {
    pub members: Vec<NodeMember>,
    #[serde(default)]
    pub plate: Option<NodePlate>,
    /// Piesa-reazem (preia forțele neechilibrate); `members.len()` = placa e fixă (piesă
    /// metalică ancorată: papuc, aparat de reazem)
    #[serde(default)]
    pub bearing: usize,
    pub service_class: ServiceClass,
    /// Redistribuire plastică între tije (doar tijele cu mod de cedare ductil)
    #[serde(default = "wc_common::defaults::yes")]
    pub plastic: bool,
    /// Lunecarea ultimă admisă a unei tije plasticizate [mm]
    #[serde(default = "crate::defaults::slip")]
    pub slip_limit: f64,
    /// Grinda stă pe stâlp: apăsarea trece prin contact, nu prin tije
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<PostRest>,
}

/// Eforturile pe o piesă, în originea nodului (kN, kNm).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MemberForces {
    #[serde(default)]
    pub n: f64,
    #[serde(default)]
    pub v: f64,
    #[serde(default)]
    pub m: f64,
    /// La stâlpul pe care stă grinda: apăsarea prin contact (> 0 = se apasă) [kN]
    #[serde(default, skip_serializing_if = "zero")]
    pub p: f64,
}

/// O ipoteză de calcul: eforturile de calcul pe fiecare piesă (aceeași ordine ca `members`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeCase {
    pub name: String,
    pub duration: LoadDuration,
    pub forces: Vec<MemberForces>,
}

/// O tijă, pentru desen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoltInfo {
    pub member: usize,
    pub p: P2,
    pub d: f64,
}

/// Rezultatul pe o tijă într-o ipoteză.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoltResult {
    /// Forța cu care tija apasă pe piesa ei [kN]
    pub f: P2,
    pub f_abs: f64,
    /// Unghiul forței față de fibrele piesei / ale piesei-țintă [°]
    pub alpha1: f64,
    pub alpha2: f64,
    /// Fv,Rd pe tijă (toate planurile, cu nef) [kN]
    pub rd: f64,
    pub utilization: f64,
    pub plastic: bool,
    /// Lunecarea [mm]
    pub slip: f64,
    pub mode: String,
    pub ductile: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemberChecks {
    pub member: usize,
    pub name: String,
    pub checks: Vec<CheckResult>,
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeCaseResult {
    pub name: String,
    pub duration: LoadDuration,
    pub bolts: Vec<BoltResult>,
    /// Eforturile necesare la piesa-reazem [kN, kNm]
    pub reaction: MemberForces,
    pub members: Vec<MemberChecks>,
    pub plate: Vec<CheckResult>,
    /// Deplasările corpurilor (ux, uy [mm], θ [mrad]); ultima e placa, dacă există
    pub displacements: Vec<[f64; 3]>,
    pub plastic_bolts: usize,
    pub converged: bool,
    pub mechanism: bool,
    pub utilization: f64,
    /// Placa în elemente finite: tensiunea von Mises pe fiecare triunghi [N/mm²]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_vm: Vec<f64>,
    /// Von Mises netezit (proiecția L²) în nodurile rețelei [N/mm²]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plate_vm_nodes: Vec<f64>,
    /// Eroarea relativă estimată a tensiunilor (Zienkiewicz–Zhu), 0..1
    #[serde(default)]
    pub plate_zz: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupInfo {
    pub member: usize,
    pub title: String,
    pub fasteners: usize,
    pub shear_planes: usize,
    /// Kser pe tijă (toate planurile) [N/mm] și Ku = 2/3·Kser
    pub k_ser: f64,
    pub k_u: f64,
    pub values: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeReport {
    pub bolts: Vec<BoltInfo>,
    /// Conturul plăcii folosit (dat sau generat)
    pub outline: Vec<P2>,
    pub groups: Vec<GroupInfo>,
    pub geometry: Vec<CheckResult>,
    pub cases: Vec<NodeCaseResult>,
    pub governing: Option<usize>,
    pub max_utilization: f64,
    pub notes: Vec<String>,
    /// Rețeaua plăcii în elemente finite (pentru desen)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plate_mesh: Option<PlateMesh>,
    /// Plăcuța perforată: poziția folosită și toate găurile ei
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perforated: Option<PerforatedInfo>,
    /// Conturul fiecărei piese în planul nodului [mm], cu capetele tăiate la față și cu pragurile
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shapes: Vec<Vec<P2>>,
    /// Locașurile pragurilor în piesele care primesc
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pockets: Vec<crate::fit::Pocket>,
}
