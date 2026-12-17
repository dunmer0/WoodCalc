//! Încărcări climatice. Deocamdată: zăpada pe acoperiș conform CR 1-1-3/2012.

pub mod snow;

pub use snow::{
    roof_snow, ExposureCondition, ImportanceClass, RoofShape, SnowCase, SnowCaseLoad, SnowSite,
};
