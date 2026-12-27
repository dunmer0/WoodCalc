//! Export IFC al pieselor de lemn din [`ExportModel`].
//!
//! Fiecare piesă devine o bară nativă (stâlp, grindă sau bară): profil dreptunghiular extrudat pe
//! lungimea de debitare, cu capetele tăiate prin planuri. Secțiunea, materialul, marca și
//! cantitățile rămân date, nu doar geometrie, deci piesele se pot edita și lista în programul BIM.
//! Unitățile: mm, m², m³, kg. Structura: proiect → amplasament → clădire → niveluri.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use serde::{Deserialize, Serialize};
use wc_common::geom::{dot3, scale3, sub3, V3};
use wc_takeoff::{takeoff::density, takeoff::Marks, ExportModel, Part};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Schema {
    #[default]
    #[serde(rename = "IFC4")]
    Ifc4,
    #[serde(rename = "IFC2X3")]
    Ifc2x3,
}

const B64: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// GlobalId de 22 de caractere, dedus din cheie: aceeași piesă are același id la fiecare export.
fn guid(key: &str) -> String {
    // FNV-1a pe 128 de biți
    let mut h: u128 = 0x6c62272e07bb014262b821756295c58d;
    for b in key.bytes() {
        h ^= b as u128;
        h = h.wrapping_mul(0x0000000001000000000000000000013b);
    }
    (0..22)
        .map(|i| {
            // primul caracter are doar 2 biți
            let sh = 126 - 6 * i;
            B64[((h >> sh) & 63) as usize] as char
        })
        .collect()
}

/// Șir STEP: apostrof dublat, caracterele ne-ASCII ca \X2\…\X0\
fn st(s: &str) -> String {
    let mut o = String::from("'");
    let mut wide = false;
    for c in s.chars() {
        let plain = c.is_ascii() && !c.is_ascii_control();
        if plain == wide {
            o.push_str(if plain { "\\X0\\" } else { "\\X2\\" });
            wide = !plain;
        }
        match c {
            '\'' => o.push_str("''"),
            '\\' => o.push_str("\\\\"),
            c if plain => o.push(c),
            c => {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    let _ = write!(o, "{u:04X}");
                }
            }
        }
    }
    if wide {
        o.push_str("\\X0\\");
    }
    o.push('\'');
    o
}

fn opt(s: &str) -> String {
    if s.is_empty() {
        "$".into()
    } else {
        st(s)
    }
}

/// Număr real STEP (cu punct zecimal obligatoriu)
fn r(x: f64) -> String {
    let x = if x.abs() < 1e-9 { 0.0 } else { x };
    let s = format!("{x:.6}");
    let s = s.trim_end_matches('0');
    s.to_string()
}

struct Step {
    body: String,
    n: usize,
    cache: BTreeMap<String, usize>,
}

impl Step {
    fn add(&mut self, e: String) -> usize {
        self.n += 1;
        let _ = write!(self.body, "#{}={};\r\n", self.n, e);
        self.n
    }
    /// Entitățile fără identitate (puncte, direcții, profile) se scriu o singură dată
    fn once(&mut self, e: String) -> usize {
        if let Some(i) = self.cache.get(&e) {
            return *i;
        }
        let i = self.add(e.clone());
        self.cache.insert(e, i);
        i
    }
    fn dir(&mut self, d: V3) -> usize {
        self.once(format!(
            "IFCDIRECTION(({},{},{}))",
            r(d[0]),
            r(d[1]),
            r(d[2])
        ))
    }
    /// Punct dat în m, scris în mm
    fn point(&mut self, p: V3) -> usize {
        let p = scale3(p, 1000.0);
        self.once(format!(
            "IFCCARTESIANPOINT(({},{},{}))",
            r(p[0]),
            r(p[1]),
            r(p[2])
        ))
    }
    fn axes(&mut self, o: V3, z: V3, x: V3) -> usize {
        let (o, z, x) = (self.point(o), self.dir(z), self.dir(x));
        self.once(format!("IFCAXIS2PLACEMENT3D(#{o},#{z},#{x})"))
    }
}

fn list(v: &[usize]) -> String {
    let s: Vec<String> = v.iter().map(|i| format!("#{i}")).collect();
    format!("({})", s.join(","))
}

/// Tipul IFC al unei piese, după direcția ei: vertical = stâlp, orizontal = grindă, altfel bară.
fn class(p: &Part) -> (&'static str, &'static str) {
    let g = p.group.to_lowercase();
    let z = p.x[2].abs();
    if g.starts_with("căprior") || g.contains("ciung") {
        ("IFCMEMBER", ".RAFTER.")
    } else if g.starts_with("montan") {
        ("IFCMEMBER", ".STUD.")
    } else if g.starts_with("contrafi") || g.starts_with("contrav") || g.starts_with("diagonal") {
        ("IFCMEMBER", ".BRACE.")
    } else if g.starts_with("pan") && z < 0.05 {
        ("IFCMEMBER", ".PURLIN.")
    } else if g.starts_with("grinzi de plan") || g.starts_with("dulap") {
        ("IFCBEAM", ".JOIST.")
    } else if g.starts_with("buiandrug") {
        ("IFCBEAM", ".LINTEL.")
    } else if g.starts_with("clește") || g.starts_with("clești") {
        ("IFCMEMBER", ".COLLAR.")
    } else if g.contains("tălp") || g.contains("talpă") || g.contains("cosoroab") {
        ("IFCMEMBER", ".PLATE.")
    } else if z > 0.99 {
        ("IFCCOLUMN", ".COLUMN.")
    } else if z < 0.05 {
        ("IFCBEAM", ".BEAM.")
    } else {
        ("IFCMEMBER", ".MEMBER.")
    }
}

/// Fișierul IFC (text ASCII). `stamp` = data și ora ISO 8601, `epoch` = aceeași, în secunde.
pub fn ifc(m: &ExportModel, schema: Schema, stamp: &str, epoch: i64) -> String {
    let v4 = schema == Schema::Ifc4;
    let marks = Marks::new(m);
    let mut s = Step {
        body: String::new(),
        n: 0,
        cache: BTreeMap::new(),
    };
    let info = &m.info;
    let person = s.add(format!(
        "IFCPERSON($,{},$,$,$,$,$,$)",
        st(if info.engineer.is_empty() {
            "-"
        } else {
            &info.engineer
        })
    ));
    let company = if info.company.is_empty() {
        "-"
    } else {
        &info.company
    };
    let org = s.add(format!("IFCORGANIZATION($,{},$,$,$)", st(company)));
    let po = s.add(format!("IFCPERSONANDORGANIZATION(#{person},#{org},$)"));
    let dev = s.add("IFCORGANIZATION($,'WoodCalc',$,$,$)".into());
    let app = s.add(format!("IFCAPPLICATION(#{dev},'1','WoodCalc','WoodCalc')"));
    let own = s.add(format!(
        "IFCOWNERHISTORY(#{po},#{app},$,.NOCHANGE.,$,$,$,{epoch})"
    ));
    let mm = s.add("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)".into());
    let m2 = s.add("IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.)".into());
    let m3 = s.add("IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.)".into());
    let rad = s.add("IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)".into());
    let kg = s.add("IFCSIUNIT(*,.MASSUNIT.,.KILO.,.GRAM.)".into());
    let units = s.add(format!(
        "IFCUNITASSIGNMENT({})",
        list(&[mm, m2, m3, rad, kg])
    ));
    let (ez, ex) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
    let world = s.axes([0.0; 3], ez, ex);
    let ctx = s.add(format!(
        "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#{world},$)"
    ));
    let sub = s.add(format!(
        "IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#{ctx},$,.MODEL_VIEW.,$)"
    ));
    let name = if info.project.is_empty() {
        "Proiect"
    } else {
        &info.project
    };
    let key = format!("woodcalc/{name}/{}", info.number);
    let project = s.add(format!(
        "IFCPROJECT('{}',#{own},{},$,$,$,{},({}),#{units})",
        guid(&format!("{key}/project")),
        st(name),
        opt(&info.phase),
        format_args!("#{ctx}"),
    ));
    let pl_site = s.add(format!("IFCLOCALPLACEMENT($,#{world})"));
    let site = s.add(format!(
        "IFCSITE('{}',#{own},{},$,$,#{pl_site},$,$,.ELEMENT.,$,$,$,$,$)",
        guid(&format!("{key}/site")),
        st(if info.location.is_empty() {
            "Amplasament"
        } else {
            &info.location
        }),
    ));
    let pl_b = s.add(format!("IFCLOCALPLACEMENT(#{pl_site},#{world})"));
    let building = s.add(format!(
        "IFCBUILDING('{}',#{own},{},$,$,#{pl_b},$,$,.ELEMENT.,$,$,$)",
        guid(&format!("{key}/building")),
        st(name),
    ));
    let rel = |s: &mut Step, k: &str, a: usize, b: &[usize]| {
        s.add(format!(
            "IFCRELAGGREGATES('{}',#{own},$,$,#{a},{})",
            guid(&format!("{key}/agg/{k}")),
            list(b)
        ))
    };
    rel(&mut s, "site", project, &[site]);
    rel(&mut s, "building", site, &[building]);

    // nivelurile, în ordinea cotelor; elementele fără nivel stau pe unul propriu
    let storey_of = |x: &wc_takeoff::Source| {
        if x.storey.is_empty() {
            ("Structură din lemn".to_string(), 0.0)
        } else {
            (x.storey.clone(), x.elevation)
        }
    };
    let used = || m.sources.iter().filter(|x| !x.parts.is_empty());
    let mut storeys: Vec<(String, f64)> = Vec::new();
    for x in used() {
        let k = storey_of(x);
        if !storeys.iter().any(|q| q.0 == k.0) {
            storeys.push(k);
        }
    }
    storeys.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut floors = Vec::new();
    for (n, z) in &storeys {
        let ax = s.axes([0.0, 0.0, *z], ez, ex);
        let pl = s.add(format!("IFCLOCALPLACEMENT(#{pl_b},#{ax})"));
        let id = s.add(format!(
            "IFCBUILDINGSTOREY('{}',#{own},{},$,$,#{pl},$,$,.ELEMENT.,{})",
            guid(&format!("{key}/storey/{n}")),
            st(n),
            r(z * 1000.0)
        ));
        floors.push((n.clone(), *z, id, pl));
    }
    if !floors.is_empty() {
        let ids: Vec<usize> = floors.iter().map(|f| f.2).collect();
        rel(&mut s, "storeys", building, &ids);
    }

    // materialele și profilele
    let mut by_mat: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    let mut contained: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let sections: BTreeSet<(String, i64, i64)> = used()
        .flat_map(|x| &x.parts)
        .map(|p| (p.material.clone(), p.b.round() as i64, p.h.round() as i64))
        .collect();
    let mut mats: BTreeMap<String, usize> = BTreeMap::new();
    let mut sets: BTreeMap<(String, String), usize> = BTreeMap::new();
    let org2 = s.once("IFCCARTESIANPOINT((0.,0.))".into());
    let x2 = s.once("IFCDIRECTION((1.,0.))".into());
    let pos2 = s.once(format!("IFCAXIS2PLACEMENT2D(#{org2},#{x2})"));
    let mut profiles: BTreeMap<(i64, i64), usize> = BTreeMap::new();
    for (mat, b, h) in &sections {
        let mid = *mats.entry(mat.clone()).or_insert_with(|| {
            s.add(if v4 {
                format!("IFCMATERIAL({},$,'wood')", st(mat))
            } else {
                format!("IFCMATERIAL({})", st(mat))
            })
        });
        let prof = *profiles.entry((*b, *h)).or_insert_with(|| {
            s.add(format!(
                "IFCRECTANGLEPROFILEDEF(.AREA.,'{b}x{h}',#{pos2},{},{})",
                r(*b as f64),
                r(*h as f64)
            ))
        });
        let set = if v4 {
            let mp = s.add(format!(
                "IFCMATERIALPROFILE('{b}x{h}',$,#{mid},#{prof},$,'LoadBearing')"
            ));
            s.add(format!(
                "IFCMATERIALPROFILESET({},$,(#{mp}),$)",
                st(&format!("{b}x{h} {mat}"))
            ))
        } else {
            mid
        };
        sets.insert((mat.clone(), format!("{b}x{h}")), set);
    }

    for x in used() {
        let (sn, sz) = storey_of(x);
        let Some(&(_, _, _, pl)) = floors.iter().find(|f| f.0 == sn) else {
            continue;
        };
        for (k, p) in x.parts.iter().enumerate() {
            let id = format!("{key}/{}/{k}/{}", x.id, p.name);
            let (b, h) = (p.b.round() as i64, p.h.round() as i64);
            // axele locale: z în lungul piesei, x pe lățimea b, y pe înălțimea h
            let ax = s.axes(sub3(p.o, [0.0, 0.0, sz]), p.x, p.y);
            let place = s.add(format!("IFCLOCALPLACEMENT(#{pl},#{ax})"));
            let dz = s.dir(ez);
            let base = s.axes([0.0; 3], ez, ex);
            let prof = profiles[&(b, h)];
            let mut solid = s.once(format!(
                "IFCEXTRUDEDAREASOLID(#{prof},#{base},#{dz},{})",
                r(p.length * 1000.0)
            ));
            for c in &p.cuts {
                let loc = |v: V3| [dot3(v, p.y), dot3(v, p.z), dot3(v, p.x)];
                let n = loc(c.n);
                // un vector din plan, pentru axa x a planului
                let t = if n[0].abs() < 0.9 {
                    [1.0 - n[0] * n[0], -n[0] * n[1], -n[0] * n[2]]
                } else {
                    [-n[1] * n[0], 1.0 - n[1] * n[1], -n[1] * n[2]]
                };
                let t = scale3(t, 1.0 / dot3(t, t).sqrt());
                let pa = s.axes(loc(sub3(c.q, p.o)), n, t);
                let plane = s.once(format!("IFCPLANE(#{pa})"));
                // normala planului arată spre interiorul piesei: se scoate partea opusă ei
                let hs = s.once(format!("IFCHALFSPACESOLID(#{plane},.T.)"));
                solid = s.add(format!(
                    "IFCBOOLEANCLIPPINGRESULT(.DIFFERENCE.,#{solid},#{hs})"
                ));
            }
            let kind = if p.cuts.is_empty() {
                "SweptSolid"
            } else {
                "Clipping"
            };
            let shape = s.add(format!(
                "IFCSHAPEREPRESENTATION(#{sub},'Body','{kind}',(#{solid}))"
            ));
            let def = s.add(format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{shape}))"));
            let (cls, pre) = class(p);
            let mark = marks.of(p);
            let tail = if v4 { format!(",{pre}") } else { String::new() };
            let e = s.add(format!(
                "{cls}('{}',#{own},{},{},{},#{place},#{def},{}{tail})",
                guid(&id),
                st(&p.name),
                st(&x.name),
                st(&p.group),
                st(&mark)
            ));
            contained.entry(sn.clone()).or_default().push(e);
            by_mat
                .entry((p.material.clone(), format!("{b}x{h}")))
                .or_default()
                .push(e);

            // proprietăți și cantități
            let mut text = |n: &str, v: &str| {
                s.once(format!(
                    "IFCPROPERTYSINGLEVALUE('{n}',$,IFCLABEL({}),$)",
                    st(v)
                ))
            };
            let props = [
                text("Marca", &mark),
                text("Grupa", &p.group),
                text("Sectiune", &format!("{b}x{h}")),
                text("Material", &p.material),
                text(
                    "Taieturi",
                    if p.angles.is_empty() {
                        "drept"
                    } else {
                        &p.angles
                    },
                ),
                text("Sursa", &x.name),
            ];
            let mut define = |tag: &str, set: String| {
                let q = s.add(set);
                s.add(format!(
                    "IFCRELDEFINESBYPROPERTIES('{}',#{own},$,$,(#{e}),#{q})",
                    guid(&format!("{id}/{tag}"))
                ));
            };
            define(
                "rp",
                format!(
                    "IFCPROPERTYSET('{}',#{own},'WoodCalc',$,{})",
                    guid(&format!("{id}/p")),
                    list(&props)
                ),
            );
            let f = if v4 { ",$" } else { "" };
            let vol = p.volume();
            let mut qs = vec![
                s.once(format!(
                    "IFCQUANTITYLENGTH('Length',$,$,{}{f})",
                    r(p.length * 1000.0)
                )),
                s.once(format!(
                    "IFCQUANTITYAREA('CrossSectionArea',$,$,{}{f})",
                    r(p.b * p.h * 1e-6)
                )),
                s.once(format!(
                    "IFCQUANTITYVOLUME('GrossVolume',$,$,{}{f})",
                    r(vol)
                )),
            ];
            if let Some(rho) = density(&p.material) {
                qs.push(s.once(format!(
                    "IFCQUANTITYWEIGHT('GrossWeight',$,$,{}{f})",
                    r(vol * rho)
                )));
            }
            let qname = match cls {
                "IFCBEAM" => "Qto_BeamBaseQuantities",
                "IFCCOLUMN" => "Qto_ColumnBaseQuantities",
                _ => "Qto_MemberBaseQuantities",
            };
            let q = s.add(format!(
                "IFCELEMENTQUANTITY('{}',#{own},'{}',$,'WoodCalc',{})",
                guid(&format!("{id}/q")),
                if v4 { qname } else { "BaseQuantities" },
                list(&qs)
            ));
            s.add(format!(
                "IFCRELDEFINESBYPROPERTIES('{}',#{own},$,$,(#{e}),#{q})",
                guid(&format!("{id}/rq"))
            ));
        }
    }
    for (n, es) in &contained {
        if let Some(f) = floors.iter().find(|f| &f.0 == n) {
            s.add(format!(
                "IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',#{own},$,$,{},#{})",
                guid(&format!("{key}/in/{n}")),
                list(es),
                f.2
            ));
        }
    }
    for (k, es) in &by_mat {
        let set = sets[k];
        // 5 = centrul de greutate al secțiunii, pe axa piesei
        let mat = if v4 {
            s.add(format!("IFCMATERIALPROFILESETUSAGE(#{set},5,$)"))
        } else {
            set
        };
        s.add(format!(
            "IFCRELASSOCIATESMATERIAL('{}',#{own},$,$,{},#{mat})",
            guid(&format!("{key}/mat/{}/{}", k.0, k.1)),
            list(es)
        ));
    }

    let (view, sch) = if v4 {
        ("ReferenceView_V1.2", "IFC4")
    } else {
        ("CoordinationView_V2.0", "IFC2X3")
    };
    format!(
        "ISO-10303-21;\r\nHEADER;\r\nFILE_DESCRIPTION(('ViewDefinition [{view}]'),'2;1');\r\nFILE_NAME({},'{stamp}',({}),({}),'WoodCalc','WoodCalc','');\r\nFILE_SCHEMA(('{sch}'));\r\nENDSEC;\r\nDATA;\r\n{}ENDSEC;\r\nEND-ISO-10303-21;\r\n",
        st(&format!("{name}.ifc")),
        st(&info.engineer),
        st(company),
        s.body
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use wc_takeoff::{CutPlane, Info, Source};

    fn model() -> ExportModel {
        let s = 0.5f64.sqrt();
        let part = |name: &str, group: &str, x: V3, y: V3, z: V3, cuts| Part {
            name: name.into(),
            group: group.into(),
            material: "C24".into(),
            b: 100.0,
            h: 200.0,
            length: 3.0,
            angles: String::new(),
            o: [1.0, 2.0, 3.0],
            x,
            y,
            z,
            cuts,
            holes: vec![],
            notches: vec![],
        };
        ExportModel {
            info: Info {
                project: "Casă d'exemplu".into(),
                ..Default::default()
            },
            waste: 0.0,
            sources: vec![Source {
                id: "a".into(),
                name: "Șarpantă".into(),
                kind: "structure".into(),
                count: 1,
                storey: "Parter".into(),
                elevation: 3.0,
                parts: vec![
                    part(
                        "Stâlp 1",
                        "Stâlpi",
                        [0.0, 0.0, 1.0],
                        [0.0, 1.0, 0.0],
                        [-1.0, 0.0, 0.0],
                        vec![],
                    ),
                    part(
                        "Căprior 1",
                        "Căpriori",
                        [s, 0.0, s],
                        [0.0, 1.0, 0.0],
                        [-s, 0.0, s],
                        vec![CutPlane {
                            n: [1.0, 0.0, 0.0],
                            q: [1.1, 2.0, 3.0],
                        }],
                    ),
                ],
                panels: vec![],
                hardware: vec![],
                notes: vec![],
            }],
        }
    }

    #[test]
    fn writes_native_bars() {
        for (sch, tag) in [(Schema::Ifc4, "IFC4"), (Schema::Ifc2x3, "IFC2X3")] {
            let t = ifc(&model(), sch, "2026-01-02T03:04:05", 1_767_323_045);
            assert!(t.is_ascii());
            assert!(t.contains(&format!("FILE_SCHEMA(('{tag}'))")));
            assert_eq!(t.matches("=IFCCOLUMN(").count(), 1);
            assert_eq!(t.matches("=IFCMEMBER(").count(), 1);
            assert_eq!(t.matches("IFCBOOLEANCLIPPINGRESULT").count(), 1);
            // același model → același fișier (id-uri stabile)
            assert_eq!(t, ifc(&model(), sch, "2026-01-02T03:04:05", 1_767_323_045));
            if let Ok(d) = std::env::var("WC_IFC_OUT") {
                std::fs::write(format!("{d}/{tag}.ifc"), &t).unwrap();
            }
        }
    }

    #[test]
    fn step_strings() {
        assert_eq!(st("d'a"), "'d''a'");
        assert_eq!(st("Șă x"), "'\\X2\\02180103\\X0\\ x'");
        assert_eq!(guid("x").len(), 22);
        assert!(matches!(guid("x").as_bytes()[0], b'0'..=b'3'));
    }
}
