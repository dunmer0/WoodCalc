//! Piesele proiectului într-o formă neutră și cantitățile lor.
//!
//! [`ExportModel`] este sursa comună pentru extrasul de materiale ([`takeoff`], [`xlsx`]), pentru
//! planșe (`wc-drawing`) și pentru IFC (`wc-ifc`): aceleași piese, aceleași lungimi de debitare și
//! aceleași mărci peste tot. Lungimile în m, secțiunile în mm.

pub mod model;
pub mod takeoff;
pub mod xlsx;

pub use model::{
    CutPlane, ExportModel, Hardware, HardwareKind, HoleAxis, Info, PanelArea, Part, PartHole,
    PartNotch, Source,
};
pub use takeoff::{takeoff, HardwareRow, PanelRow, SectionTotal, Takeoff, WoodRow};
