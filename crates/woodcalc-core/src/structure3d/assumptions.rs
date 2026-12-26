//! Ipotezele de calcul ale unei structuri 3D, scrise din datele modelului: ce rigidități intră în
//! calcul, cum sunt legate barele, cum ajung încărcările pe ele și între ce puncte se măsoară
//! flambajul și săgeata. Se arată în fila „Rezultate” și în breviar, ca să poată fi verificate.

use serde::{Deserialize, Serialize};

use super::*;

/// O ipoteză: subiectul, ce s-a considerat și, unde e cazul, articolul din normă.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assumption {
    pub topic: String,
    pub text: String,
    #[serde(default)]
    pub reference: Option<String>,
}

fn item(topic: &str, text: String, reference: &str) -> Assumption {
    Assumption {
        topic: topic.into(),
        text,
        reference: (!reference.is_empty()).then(|| reference.into()),
    }
}

/// „1 bară” / „n bare”.
fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// Ipotezele modelului, în ordinea în care se parcurge calculul.
pub fn assumptions(inp: &Structure3dInput, stability: Option<&StabilityInfo>) -> Vec<Assumption> {
    let mut out = Vec::new();
    let semi = inp
        .bars
        .iter()
        .filter(|b| has_springs(&b.end_i) || has_springs(&b.end_j))
        .count();
    let joined = inp.sections.iter().any(|g| g.joined().is_some());
    let plates = inp.surfaces.iter().any(|s| s.bracing.is_some());

    // model și rigidități
    let mut t = "Structura se calculează ca un cadru spațial din bare (cu deformația din forță tăietoare), cu axele barelor prin noduri. La ordinul 1 intră rigiditățile medii, E0,mean și Gmean.".to_string();
    if semi > 0 || joined || plates {
        t += " Îmbinările semi-rigide, piesele prinse cu tije și plăcile intră cu Ku = 2/3·Kser la SLU și cu Kser la SLS.";
    }
    out.push(item("Model și rigidități", t, "EC5 2.2.2, 7.1"));
    let steel = inp
        .bars
        .iter()
        .filter(|b| {
            inp.sections
                .get(b.section)
                .is_some_and(|g| g.steel.is_some())
        })
        .count();
    if steel > 0 {
        out.push(item(
            "Bare de oțel",
            format!(
                "{} din profile de oțel: intră în model cu E = 210 000 N/mm² și cu caracteristicile profilului (fără reducere la ordinul 2) și se verifică după SR EN 1993-1-1, cu aceleași lungimi de flambaj și de deversare ca barele de lemn. Interacțiunea compresiune + încovoiere folosește Anexa B cu Cm = 1,0 (acoperitor), iar încărcarea se consideră în centrul de tăiere. Săgeata lor nu are fluaj. Îmbinările oțel–lemn din noduri nu se calculează.",
                count(steel, "bară este", "bare sunt")
            ),
            "SR EN 1993-1-1 6.2, 6.3, Anexa B",
        ));
    }

    out.push(match stability {
        Some(s) => item(
            "Ordinul 2",
            format!(
                "Fiecare combinație SLU se calculează pe structura deformată, cu o înclinare inițială φ = {} rad pe rând în patru sensuri și cu rigiditățile de calcul, E_mean / γM (la îmbinări Ku / γM). Săgețile și eforturile date îmbinărilor rămân de ordinul 1. Curbura inițială a barelor nu se modelează: e cuprinsă în verificarea la flambaj a fiecărei bare (kc).",
                format!("{:.4}", s.phi).replace('.', ",")
            ),
            "EC5 2.2.2(3), 2.4.1, 5.4.4",
        ),
        None => item(
            "Ordinul 1",
            "Eforturile sunt de ordinul 1, prin suprapunerea ipotezelor. Stabilitatea se verifică pe fiecare bară, cu lungimea ei de flambaj; stâlpii al căror capăt se poate deplasa lateral sunt semnalați, cu β-ul de care au nevoie.".into(),
            "EC5 6.3.2",
        ),
    });

    // legături
    let ends = 2 * inp.bars.len();
    let hinged = inp
        .bars
        .iter()
        .map(|b| b.hinge_i as usize + b.hinge_j as usize)
        .sum::<usize>();
    let mut t = format!(
        "Din {ends} capete de bară, {hinged} sunt articulate (fără My și Mz; forța axială, forțele tăietoare și torsiunea se transmit), iar restul sunt legate rigid sau trec continuu prin nod."
    );
    if semi > 0 {
        t += &format!(
            " {} cu legături semi-rigide la capete.",
            count(semi, "bară are", "bare sunt")
        );
    }
    let one_way = inp
        .bars
        .iter()
        .filter(|b| b.tension_only || b.compression_only)
        .count();
    if one_way > 0 {
        t += &format!(
            " {} doar la întindere sau doar la compresiune: fiecare combinație se calculează separat, cu ele scoase din lucru unde e cazul.",
            count(one_way, "bară lucrează", "bare lucrează")
        );
    }
    let ecc_calc = inp
        .bars
        .iter()
        .filter(|b| b.ecc.is_some_and(|e| e.calc && (e.y != 0.0 || e.z != 0.0)))
        .count();
    let ecc_draw = inp
        .bars
        .iter()
        .filter(|b| b.ecc.is_some_and(|e| !e.calc && (e.y != 0.0 || e.z != 0.0)))
        .count();
    if ecc_calc > 0 {
        t += &format!(
            " {} excentricitatea în calcul, ca brațe rigide la capete.",
            count(ecc_calc, "bară are", "bare au")
        );
    }
    if ecc_draw > 0 {
        t += &format!(
            " {} doar în desen: în calcul axa lor trece prin noduri.",
            count(ecc_draw, "bară e deplasată", "bare sunt deplasate")
        );
    }
    out.push(item("Legăturile barelor", t, ""));

    // reazeme
    let own = &inp.supports;
    let fixed = own.iter().filter(|s| s.rx || s.ry || s.rz).count();
    let elastic = own
        .iter()
        .filter(|s| s.k.iter().any(|k| k.is_some()))
        .count();
    let push = own.iter().filter(|s| s.compression_only).count();
    let mut t = format!(
        "{}: {} cu rotiri blocate, {} doar cu deplasări blocate.",
        count(own.len(), "reazem", "reazeme"),
        fixed,
        own.len() - fixed
    );
    if elastic > 0 {
        t += &format!(" {} elastice.", count(elastic, "este", "sunt"));
    }
    if push > 0 {
        t += &format!(
            " {} la smulgere: se desprind în combinațiile SLU în care reacțiunea ar trage în jos.",
            count(push, "nu ține", "nu țin")
        );
    } else if !own.is_empty() {
        t += " Toate țin și la smulgere: reacțiunile de ridicare trebuie preluate de ancoraje.";
    }
    out.push(item("Reazeme", t, ""));

    if !inp.walls.is_empty() {
        let racking = inp.walls.iter().filter(|w| w.racking).count();
        let flexible = inp.walls.iter().filter(|w| w.k_plane.is_some()).count();
        let mut t = format!(
            "{} din model nu intră ca elemente finite: nodurile de pe talpa lor de sus sunt reazeme, iar reacțiunile se dau peretelui, care se verifică separat. Perpendicular pe perete nodurile sunt ținute (de șaiba planșeului sau a acoperișului ori de pereții transversali).",
            count(inp.walls.len(), "perete", "pereți")
        );
        if flexible > 0 {
            t += &format!(
                " În planul lor, {} cu rigiditatea reală (plăcile și lunecarea tijelor, împărțită pe nodurile de pe talpă), deci forțele orizontale se împart între pereți și cadre după rigiditate.",
                count(flexible, "perete intră", "pereți intră")
            );
        }
        if racking > flexible {
            t += &format!(
                " {} rigid în planul lui: ia toată forța orizontală din dreptul lui.",
                count(
                    racking - flexible,
                    "perete e considerat",
                    "pereți sunt considerați"
                )
            );
        }
        if racking < inp.walls.len() {
            t += " Pereții fără contravântuire nu țin nimic în planul lor.";
        }
        out.push(item("Pereți", t, "EC5 9.2.4"));
    }

    // încărcări
    if inp.self_weight {
        out.push(item(
            "Greutatea proprie",
            "Greutatea barelor se adaugă singură, din densitatea medie a lemnului, la prima acțiune permanentă. Învelitoarea, astereala și finisajele se dau ca încărcări pe suprafețe.".into(),
            "",
        ));
    } else {
        out.push(item(
            "Greutatea proprie",
            "Greutatea proprie a barelor nu se adaugă automat: trebuie cuprinsă în încărcările date.".into(),
            "",
        ));
    }
    if !inp.surfaces.is_empty() {
        let chosen = inp
            .surfaces
            .iter()
            .filter(|s| s.carriers.as_ref().is_some_and(|c| !c.is_empty()))
            .count();
        let mut t = "Încărcarea de pe o suprafață nu se dă unei plăci: fiecare punct al suprafeței merge la cea mai apropiată bară purtătoare din planul ei (fâșii aferente), fără continuitate între fâșii. Purtătoarele sunt barele paralele cele mai numeroase (căpriorii sau grinzile, dacă sunt cel puțin trei), altfel toate barele din plan.".to_string();
        if chosen > 0 {
            t += &format!(
                " La {} purtătoarele au fost alese de mână.",
                count(chosen, "suprafață", "suprafețe")
            );
        }
        out.push(item("Încărcările de pe suprafețe", t, ""));
        out.push(item(
            "Vânt",
            match &inp.wind_zones {
                Some(_) => "Vântul se pune pe zonele acoperișului (margini, colțuri, coamă), pe patru direcții, fiecare direcție și semn ca ipoteză separată, exclusivă cu celelalte. Coeficientul se ia după aria aferentă a barei purtătoare.".to_string(),
                None => "Vântul se pune cu un singur coeficient de presiune pe fiecare suprafață, cel dat în date; zonele de margine și de colț nu se disting.".to_string(),
            },
            "CR 1-1-4/2012 cap. 4",
        ));
        out.push(item(
            "Zăpadă",
            match &inp.snow_drift {
                Some(_) => "Zăpada neaglomerată cu μ1 după panta fiecărei suprafețe, plus ipotezele de zăpadă aglomerată cerute în date.".to_string(),
                None => "Doar zăpada neaglomerată, cu μ1 după panta fiecărei suprafețe; aglomerările nu sunt luate în calcul.".to_string(),
            },
            "CR 1-1-3/2012 cap. 5",
        ));
    }
    if inp.seismic.is_some() {
        out.push(item(
            "Seism",
            "Forțe laterale echivalente din masa modelului, pe X și pe Y, combinate 1,0 + 0,3, cu excentricitate accidentală.".into(),
            "P100-1/2013 4.5.3.2",
        ));
    }

    // verificări
    let beta = inp
        .bars
        .iter()
        .filter(|b| (b.beta_y - 1.0).abs() > 1e-9 || (b.beta_z - 1.0).abs() > 1e-9)
        .count();
    let ltb = inp.bars.iter().filter(|b| b.ltb_braced).count();
    let mut t = "Barele coliniare legate rigid cap la cap se verifică drept o singură piesă. Lungimea de flambaj se măsoară între nodurile în care piesa e ținută lateral de restul structurii (rigiditate cel puțin 4·N/a), înmulțită cu β; capetele piesei se consideră ținute. Lungimea de deversare e distanța dintre aceleași reazeme laterale, cu încărcarea considerată pe axa barei.".to_string();
    t += &if beta > 0 {
        format!(
            " {} β diferit de 1, dat de mână.",
            count(beta, "bară are", "bare au")
        )
    } else {
        " Toate barele au β = 1.".to_string()
    };
    if ltb > 0 {
        t += &format!(
            " {} lateral continuu, fără verificare la deversare.",
            count(ltb, "bară e legată", "bare sunt legate")
        );
    }
    out.push(item("Flambaj și deversare", t, "EC5 6.3.2, 6.3.3, 9.2.5.2"));
    out.push(item(
        "Verificarea secțiunilor",
        "Fiecare bară se verifică în stațiile ei, în fiecare combinație SLU, cu eforturile din aceeași stație și aceeași combinație (N, Vy, Vz, T, My, Mz), cu kmod după acțiunea cea mai scurtă din combinație. Slăbirile din îmbinări (chertări, găuri) se verifică la îmbinare, nu aici.".into(),
        "EC5 cap. 6",
    ));
    out.push(item(
        "Săgeți",
        "Săgeata se măsoară față de coarda dintre reazemele piesei (la console, față de capătul ținut), pe cele două direcții ale secțiunii, din calculul de ordinul 1. Valoarea finală cuprinde fluajul, cu kdef și ψ2 pe fiecare acțiune. Deplasarea de ansamblu a structurii (de exemplu legănarea unui cadru) nu are o limită verificată: se vede în deformata pe combinațiile SLS.".into(),
        "EC5 2.2.3, 7.2",
    ));
    out.push(item(
        "Îmbinări",
        "Îmbinările din noduri se calculează separat, în planul nodului, cu eforturile de la capetele barelor pe fiecare acțiune (ordinul 1). Rigiditatea unei îmbinări intră în calculul structurii doar dacă a fost dată ca legătură semi-rigidă.".into(),
        "EC5 cap. 8",
    ));
    out
}
