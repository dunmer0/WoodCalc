//! Îmbinări cu elemente de tip tijă (SR EN 1995-1-1 cap. 8, NP 005-2022 cap. 4.5).
//!
//! Formulele Johansen au dimensiuni fracționare (√(My·fh·d)), așa că în interiorul acestui crate
//! se lucrează în f64 cu unitățile EC5: **N, mm, N/mm², Nmm**. La granița JSON forțele sunt în kN,
//! momentele în kNm și dimensiunile în mm, ca în restul aplicației.
//!
//! Module:
//! - [`fastener`]: tija (cui neted / cu profil, șurub, bulon, dorn), My,Rk, diametrul efectiv;
//! - [`capacity`]: fh,k, modurile de cedare Johansen lemn-lemn (8.6, 8.7) și oțel-lemn (8.9–8.13),
//!   efectul de frânghie, clasificarea ductil / neductil pentru NP 005;
//! - [`spacing`]: distanțele minime (Tabelele 8.2, 8.4, 8.5) și nef (8.17, 8.34);
//! - [`block`]: ruperea în bloc / în fișă și forfecarea în rând la capătul piesei (Anexa A);
//! - [`axial`]: smulgerea cuielor și a șuruburilor, buloane întinse (șaibă + tijă);
//! - [`slip`]: modulul de lunecare Kser (Tabel 7.1);
//! - [`panel`]: plăci OSB / placaj prinse de cadru (placarea pereților), fh,k 8.20 / 8.22, kmod;
//! - [`punched`]: plăci metalice perforate (multi-cui), ancorarea și capacitatea plăcii (8.8);
//! - [`connector`]: conectori gata făcuți (colțare, papuci) cu capacitățile din ETA, pe direcții;
//! - [`seat`]: căprior așezat cu crestătură pe pană, prins cu șuruburi;
//! - [`joint`]: verificarea unei îmbinări (grup de tije cu N, V, M și forță axială).

pub mod axial;
pub mod block;
pub mod capacity;
pub mod connector;
pub mod fastener;
pub mod joint;
pub mod panel;
pub mod punched;
pub mod seat;
pub mod slip;
pub mod spacing;
pub mod step_joint;

pub use connector::{check_connector, ConnectorCase, ConnectorReport, ConnectorSpec};
pub use fastener::{Fastener, FastenerKind};
pub use joint::{
    check_joint, fastener_shear, FastenerShear, JointCase, JointMember, JointReport, JointSpec,
    JointType,
};
