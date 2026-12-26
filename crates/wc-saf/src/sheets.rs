//! Foile și coloanele SAF 2.0.0 scrise de export, cu numele exacte din fișierul de exemplu
//! oficial („SAF example HOUSE metric ZYX 2.0.0”). Programele le caută după aceste nume.

pub const PROJECT: &str = "Project";
pub const PROJECT_ROWS: [&str; 6] = [
    "Name",
    "Description",
    "Project nr",
    "Created",
    "Last update",
    "Id",
];

pub const MODEL: &str = "Model";
pub const MODEL_ROWS: [&str; 15] = [
    "Name",
    "Description",
    "Discipline",
    "Level of detail",
    "Status",
    "Created",
    "Last update",
    "Source type",
    "Source application",
    "Global coordinate system",
    "LCS of cross-section",
    "System of units",
    "SAF Version",
    "National code",
    "Id",
];

pub const MATERIAL: &str = "StructuralMaterial";
pub const MATERIAL_COLS: [&str; 11] = [
    "Name",
    "Type",
    "Subtype",
    "Quality",
    "Unit mass [kg/m3]",
    "E modulus [MPa]",
    "G modulus [MPa]",
    "Poisson coefficient",
    "Thermal expansion [1/K]",
    "Design properties",
    "Id",
];

pub const SECTION: &str = "StructuralCrossSection";
pub const SECTION_COLS: [&str; 16] = [
    "Name",
    "Material",
    "Cross-section Type",
    "Shape",
    "Parameters [mm]",
    "Profile",
    "Form code",
    "Description ID of the profile",
    "A [m2]",
    "Iy [m4]",
    "Iz [m4]",
    "It [m4]",
    "Iw [m6]",
    "Wply [m3]",
    "Wplz [m3]",
    "Id",
];

pub const NODE: &str = "StructuralPointConnection";
pub const NODE_COLS: [&str; 5] = [
    "Name",
    "Coordinate X [m]",
    "Coordinate Y [m]",
    "Coordinate Z [m]",
    "Id",
];

pub const MEMBER: &str = "StructuralCurveMember";
pub const MEMBER_COLS: [&str; 30] = [
    "Name",
    "Cross section",
    "Arbitrary definition",
    "Type",
    "Nodes",
    "Segments",
    "Begin node",
    "End node",
    "Internal nodes",
    "Length [m]",
    "Geometrical shape",
    "LCS",
    "LCS Rotation [deg]",
    "Coordinate X [m]",
    "Coordinate Y [m]",
    "Coordinate Z [m]",
    "System line",
    "Structural Y Eccentricity of Beg Node [mm]",
    "Structural Y Eccentricity of End Node [mm]",
    "Structural Z Eccentricity of Beg Node [mm]",
    "Structural Z Eccentricity of End Node [mm]",
    "Analysis Y Eccentricity of Beg Node [mm]",
    "Analysis Y Eccentricity of End Node [mm]",
    "Analysis Z Eccentricity of Beg Node [mm]",
    "Analysis Z Eccentricity of End Node [mm]",
    "Layer",
    "Behaviour in analysis",
    "Color",
    "Parent ID",
    "Id",
];

pub const SUPPORT: &str = "StructuralPointSupport";
pub const SUPPORT_COLS: [&str; 16] = [
    "Name",
    "Type",
    "Node",
    "ux",
    "uy",
    "uz",
    "fix",
    "fiy",
    "fiz",
    "Stiffness X [MN/m]",
    "Stiffness Y [MN/m]",
    "Stiffness Z [MN/m]",
    "Stiffness Fix [MNm/rad]",
    "Stiffness Fiy [MNm/rad]",
    "Stiffness Fiz [MNm/rad]",
    "Id",
];

pub const HINGE: &str = "RelConnectsStructuralMember";
pub const HINGE_COLS: [&str; 17] = [
    "Name",
    "Member",
    "Position",
    "ux",
    "uy",
    "uz",
    "fix",
    "fiy",
    "fiz",
    "Stiffness X [MN/m]",
    "Stiffness Y [MN/m]",
    "Stiffness Z [MN/m]",
    "Stiffness Fix [MNm/rad]",
    "Stiffness Fiy [MNm/rad]",
    "Stiffness Fiz [MNm/rad]",
    "Parent ID",
    "Id",
];

pub const GROUP: &str = "StructuralLoadGroup";
pub const GROUP_COLS: [&str; 5] = ["Name", "Load group type", "Relation", "Load type", "Id"];

pub const CASE: &str = "StructuralLoadCase";
pub const CASE_COLS: [&str; 7] = [
    "Name",
    "Description",
    "Action type",
    "Load group",
    "Load type",
    "Duration",
    "Id",
];

pub const COMBINATION: &str = "StructuralLoadCombination";
/// Coloanele fixe; după ele vin câte trei pentru fiecare caz ([`combination_term`]), apoi „Id”.
pub const COMBINATION_COLS: [&str; 4] = ["Name", "Description", "Category", "National standard"];
/// Coloanele termenului `n` (de la 1) al unei combinații.
pub fn combination_term(n: usize) -> [String; 3] {
    [
        format!("Load Factor {n}"),
        format!("Multiplier {n}"),
        format!("Load Case name {n}"),
    ]
}

pub const POINT_ACTION: &str = "StructuralPointAction";
pub const POINT_ACTION_COLS: [&str; 16] = [
    "Name",
    "Type",
    "Direction",
    "Force action",
    "Reference node",
    "Reference member",
    "Value [kN]",
    "Vector (X;Y;Z) [kN]",
    "Load case",
    "Coordinate system",
    "Origin",
    "Coordinate definition",
    "Position x [m]",
    "Repeat (n)",
    "Delta x [m]",
    "Id",
];

pub const POINT_MOMENT: &str = "StructuralPointMoment";
pub const POINT_MOMENT_COLS: [&str; 15] = [
    "Name",
    "Type",
    "Direction",
    "Force action",
    "Reference node",
    "Reference member",
    "Value [kNm]",
    "Load case",
    "Coordinate system",
    "Origin",
    "Coordinate definition",
    "Position x [m]",
    "Repeat (n)",
    "Delta x [m]",
    "Id",
];

pub const CURVE_ACTION: &str = "StructuralCurveAction";
pub const CURVE_ACTION_COLS: [&str; 26] = [
    "Name",
    "Type",
    "Force action",
    "Distribution",
    "Direction",
    "Value 1 [kN/m]",
    "Value 2 [kN/m]",
    "Vector 1(X;Y;Z) [kN/m]",
    "Vector 2(X;Y;Z) [kN/m]",
    "Member",
    "Member rib",
    "2D Member",
    "Edge",
    "Internal edge",
    "Load case",
    "Coordinate system",
    "Location",
    "Coordinate definition",
    "Origin",
    "Extent",
    "Start point [m]",
    "End point [m]",
    "Eccentricity ey [mm]",
    "Eccentricity ez [mm]",
    "Parent ID",
    "Id",
];
