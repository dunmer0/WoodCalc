//! Datele comune tuturor verificărilor unui perete și rezultatele strânse pe parcurs.

use wc_actions::{Action, Combination};
use wc_common::units::{in_m, in_mm};
use wc_common::{CheckResult, GRAVITY};
use wc_ec5::MemberDesign;

use super::actions::WallActions;
use super::links::LinkedStuds;
use super::{
    BracingResult, LintelResult, RackingResult, WallActionLoad, WallBearing, WallError, WallFrame,
    WallInput, WallMemberResult, WallVierendeel,
};
use crate::joints::RoofJointResult;

pub(super) fn geo<T>(msg: &str) -> Result<T, WallError> {
    Err(WallError::Geometry(msg.into()))
}

/// Ce folosesc toate verificările peretelui: geometria, acțiunile și încărcările pe un montant.
pub(super) struct WallCtx<'a> {
    pub inp: &'a WallInput,
    /// Înălțimea montanților [m]
    pub h: f64,
    /// Distanța de calcul dintre montanți [m]
    pub s: f64,
    pub actions: &'a [Action],
    /// Încărcările peretelui pe fiecare acțiune
    pub loads: &'a [WallActionLoad],
    pub combos: &'a [Combination],
    /// Indicele acțiunii permanente (pe ea intră greutatea proprie)
    pub g_idx: usize,
    /// Forțele concentrate pe acțiuni [kN], în ordinea `WallInput::point_loads`
    pub point_values: &'a [Vec<f64>],
    /// Distanța dintre încărcările de pe talpa superioară [m]
    pub load_spacing: Option<f64>,
    /// Vântul pe fațadă: presiunea [kN/m²], forța din planul peretelui [kN] și acțiunea ei
    pub facade: (f64, f64),
    pub facade_action: Option<usize>,
    /// Montantul, talpa superioară și talpa inferioară
    pub st: &'a MemberDesign,
    pub tp: &'a MemberDesign,
    pub bp: &'a MemberDesign,
    /// Grupul de montanți al unei fețe (la cadrul dublu, cei `per_face` montanți alăturați)
    pub st_g: MemberDesign,
    /// Cadru dublu (module cu două fețe de montanți)
    pub double: bool,
    /// Numărul de fețe (1 sau 2) și numărul de montanți alăturați pe o față
    pub faces_n: f64,
    pub per_face: usize,
    /// Partea din încărcarea de sus preluată de fața cea mai încărcată (1 la cadrul simplu)
    pub share: f64,
    /// Excentricitatea încărcării de sus față de axa montantului [m]
    pub e: f64,
    /// Greutatea peretelui pe grupul de montanți al unei fețe [kN/m de înălțime]
    pub wall_g: f64,
    /// Excentricitatea planșeului prins la fața peretelui [m]
    pub e_face: f64,
    /// Pe montantul curent, pe acțiuni: compresiunea de sus [kN], forța de la planșeul prins la
    /// față [kN] și vântul [kN/m]
    /// Lățimea de pe care montantul curent strânge încărcarea de sus [m]
    pub a_top: f64,
    pub n_top: Vec<f64>,
    pub n_face: Vec<f64>,
    pub q_wind: Vec<f64>,
    /// Perete placat: plăcile țin montanții la flambaj în planul peretelui
    pub sheathed: bool,
    /// Lungimea de flambaj în planul peretelui [m]; `None` = blocat de placare
    pub l_z: Option<f64>,
}

impl<'a> WallCtx<'a> {
    pub fn new(
        inp: &'a WallInput,
        h: f64,
        s: f64,
        acts: &'a WallActions,
        notes: &mut Vec<String>,
    ) -> Result<Self, WallError> {
        let loads = &acts.loads;
        let load_spacing = acts.load_spacing;
        // greutatea peretelui și a montantului
        let st = &inp.members.stud;
        let stud_w = in_m(st.section.b)
            * in_m(st.section.h)
            * wc_common::units::in_kg_m3(st.material.props().rho_mean)
            * GRAVITY
            / 1000.0;
        // module cu cadru dublu: fiecare față e un șir de montanți; încărcarea de sus se împarte pe
        // fețe după excentricitate (pârghie între axele fețelor), vântul în mod egal (aceeași
        // rigiditate, fără conlucrare între fețe)
        let e_in = inp.eccentricity / 1000.0;
        let (faces_n, share, per_face, e) = match inp.frame {
            WallFrame::Single => (1.0, 1.0, 1usize, e_in),
            WallFrame::Double {
                thickness,
                studs_per_face,
            } => {
                let d = (thickness - in_mm(st.section.h)) / 1000.0;
                if d <= 0.0 {
                    return geo(
                        "grosimea panoului trebuie să fie mai mare decât adâncimea montanților",
                    );
                }
                let share = 0.5 + e_in.abs() / d;
                notes.push(format!(
                "Module cu cadru dublu: {studs_per_face} montanți pe față la fiecare îmbinare, \
                 distanța dintre axele fețelor d = {:.0} mm; fața cea mai încărcată preia \
                 {:.0}% din încărcarea de sus (½ + e/d){}. Miezul (paie) și tencuiala nu se iau \
                 în calcul.",
                d * 1000.0,
                share * 100.0,
                if inp.face_links.is_some() {
                    ""
                } else {
                    ", vântul se împarte egal pe fețe, fără conlucrare între ele"
                }
            ));
                if share > 1.0 {
                    notes.push(
                    "Excentricitatea depășește jumătate din distanța dintre fețe: fața opusă e \
                     întinsă (prinderile ei la tălpi trebuie verificate separat)."
                        .into(),
                );
                }
                (2.0, share, studs_per_face.max(1), 0.0)
            }
        };
        let double = faces_n > 1.0;
        // greutatea pe grupul de montanți al unei fețe [kN/m de înălțime]
        let wall_g = inp.dead_load * s / faces_n + stud_w * per_face as f64;
        let st_g = st.widened(per_face);

        let a_top = load_spacing.map_or(s, |a| a.max(s));
        let n_top: Vec<f64> = loads.iter().map(|l| l.q_top * a_top * share).collect();
        // planșeul prins la fața interioară: toată reacțiunea pe fața aceea (la cadrul dublu nu se
        // împarte), cu excentricitatea h/2 + jumătate din grosimea riglei de bordaj
        let ledger = inp.floor.as_ref().and_then(|f| f.ledger.as_ref());
        let e_face =
            in_m(st.section.h) / 2.0 + ledger.map_or(0.0, |l| in_m(l.member.section.b) / 2.0);
        let n_face: Vec<f64> = loads.iter().map(|l| l.q_face * s).collect();
        let q_wind: Vec<f64> = loads.iter().map(|l| l.w * s / faces_n).collect();
        let sheathed = inp.sheathing.sides > 0 && !double;
        let l_z = if sheathed {
            None
        } else {
            Some(inp.nogging_spacing.unwrap_or(h).min(h))
        };
        Ok(WallCtx {
            inp,
            h,
            s,
            actions: &acts.actions,
            loads,
            combos: &acts.combos,
            g_idx: acts.g_idx,
            point_values: &acts.point_values,
            load_spacing,
            facade: acts.facade,
            facade_action: acts.facade_action,
            st,
            tp: &inp.members.top_plate,
            bp: &inp.members.bottom_plate,
            st_g,
            double,
            faces_n,
            per_face,
            share,
            e,
            wall_g,
            e_face,
            a_top,
            n_top,
            n_face,
            q_wind,
            sheathed,
            l_z,
        })
    }
}

/// Rezultatele peretelui, strânse pe rând de fiecare verificare.
#[derive(Default)]
pub(super) struct WallParts {
    pub members: Vec<WallMemberResult>,
    pub bearings: Vec<WallBearing>,
    pub lintels: Vec<LintelResult>,
    pub vierendeels: Vec<WallVierendeel>,
    pub joints: Vec<RoofJointResult>,
    pub rules: Vec<CheckResult>,
    pub notes: Vec<String>,
    /// Montanții legați cu șipci între fețe (cadru dublu); șipca și prinderea ei se trec la
    /// sfârșitul listelor
    pub linked_studs: Option<LinkedStuds>,
    pub link_member: Option<WallMemberResult>,
    pub link_joint: Option<RoofJointResult>,
    pub racking: Option<RackingResult>,
    pub bracing: Option<BracingResult>,
}
