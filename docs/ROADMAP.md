# WoodCalc – roadmap

Calcul simplificat al elementelor din lemn (fără elemente finite), conform
SR EN 1995-1-1:2004 + A1:2008 + AC:2006 + NB:2008, NP 005-2022 și CR 0-2012.

## Decizii

- Zăpada și vântul se introduc de utilizator (s_k, q_b sau încărcări pe element);
  aplicația calculează doar coeficienții. Fără zonare CR 1-1-3 / CR 1-1-4.
- Combinațiile după CR 0-2012. kmod se ia după acțiunea de durata cea mai scurtă din combinație.
- Calcul static simplificat: formule de bară și metoda deplasărilor pe bare 2D.
- Ordinea: elemente individuale în nucleu, apoi compunerea lor în modele parametrice.
- Ordinea etapelor (2026-12-17): întâi închidem șarpanta, apoi fermele (de acoperiș și grinzi
  cu zăbrele cu tălpi paralele), apoi îmbinările și abia după aceea pereții timberframe.

## Etapa 1 – nucleu și verificări element ✅ (acest PR)

- [x] Materiale EN 338 (C14–C40) și EN 14080 (GL20h–GL32h, GL24c–GL32c)
- [x] kmod, kdef, γM (NB: valorile recomandate), kh, kcr = 0,67, km, βc
- [x] SLU: întindere, compresiune, încovoiere oblică, forfecare, compresiune ⊥ fibre (reazem),
      întindere/compresiune cu încovoiere, flambaj (6.23/6.24), deversare (6.33/6.35)
- [x] SLS: săgeată instantanee și finală netă (EC5 2.3.2.2), limite NB Tabel 7.2/7.3 (RO)
- [x] Combinații CR 0-2012: SLU fundamental, SLS caracteristic / frecvent / cvasipermanent, grupuri exclusive
- [x] Mod „eforturi directe” și mod „eforturi caracteristice pe acțiuni” cu combinații automate
- [x] Aplicația Tauri + frontend Svelte separat

## Etapa 2 – încărcări și calcul static ✅

- [x] Crate `wc-statics`: metoda deplasărilor pe bare 2D, bare Timoshenko (cu deformația din forfecare), articulații
- [x] Grinzi simple, continue, cu console, înclinate (căpriori); lungimi pe proiecție
- [x] Încărcări pe suprafață (× interax), liniare și concentrate; pe proiecție, pe lungime sau perpendiculare
- [x] Greutate proprie automată (ρmean)
- [x] Combinații CR 0 pe acțiunile care încarcă elementul; verificări EC5 în fiecare stație
- [x] Săgeți din solver (instantanee și finală netă, kdef, ψ2), reacțiuni și verificarea reazemului
- [x] Interfață după macheta A: arbore de elemente, schemă, diagrame M/V/N/săgeată, verificări colorate
- [x] Salvare automată și export / import proiect (JSON)
- [x] Zăpadă CR 1-1-3/2012: γIs, Ce, Ct, μ1/μ2, cazurile (i)–(iii) pentru acoperiș în două ape, parazăpezi (crate `wc-loads`, încărcare „Zăpadă CR 1-1-3” pe element)
- [x] Aglomerări de zăpadă pe element și pe căpriorii șarpantei: dolie între două ape (CR 1-1-3 5.3), lângă o construcție mai înaltă (5.5) sau un parapet (6.1), ca ipoteză de zăpadă separată „S (aglomerată)”
- [x] Vânt CR 1-1-4/2012: qp(z) din qb și categoria de teren, γIw, cpe pe zone F–J (acoperiș cu una/două pante, cpe,1/cpe,10 după arie), cpi +0,2/−0,3, aplicat automat ca W+ / W−
- [x] Vânt: direcția θ = 90° pe element (Tabel 4.3b / 4.4b), elemente de perete (zonele A–E, presiunea din D și suctiunea zonei alese)
- [ ] Vânt: orografie, presiune interioară cu deschidere dominantă
- [x] Foc, SR EN 1995-1-2, metoda secțiunii reduse (R30 / R60 / altă durată): grinzi, căpriori, stâlpi, piesele șarpantei, barele din Structuri 3D, eforturi directe; gruparea de incendiu cu ψ1 sau ψ2; în breviar. Fără panourile PAECO, îmbinări și protecții
- [x] LVL (EN 14374) ca material: clasele LVL 32 P … 50 P, 32 C, 36 C, pe cant (k_h cu exponentul s, k_l la întindere, γM = 1,2)
- [x] Torsiune cu k_shape din amendamentul A2:2014: min(1 + 0,05·h/b; 1,3)
- [x] Încărcări pe porțiuni și trapezoidale / triunghiulare din interfață
- [ ] Salvare prin dialogul nativ Tauri

## Etapa 3 – șarpantă parametrică

- [x] Șarpantă pe scaune: căpriori (cu streașină), pană intermediară și/sau de coamă, popi, contrafișe
- [x] Transmiterea încărcărilor în lanț pe acțiuni: căprior → pană → pop / contrafișă, apoi combinații CR 0 pentru fiecare element
- [x] Desen schematic al secțiunii transversale, cu utilizarea pe elemente
- [x] Căpriori din bucăți: înnădire pe pană (articulație pe reazem), articulație Gerber în deschidere, petrecere peste pană (continuu; îmbinarea în etapa 5)
- [x] Vedere în lung: popi în poziții alese, contrafișe pe fiecare parte a popului, console la capetele penei, căpriori ca forțe concentrate pe pană; toate elementele calculate, cele care nu trec marcate
- [x] Căpriori articulați între ei la coamă (fără pană de coamă): cele două ape calculate împreună, împingerea la cosoroabe, vânt pe apa expusă / neexpusă (inclusiv presiune + suctiune), zăpada (ii) cu 0,5·μ pe o apă
- [x] Clești la nivelul penei intermediare (întindere / compresiune, EC5)
- [x] Clești la cota aleasă (față de cosoroabă), clești fără pană intermediară (șarpantă cu căpriori și clești)
- [x] Cosoroabe: strivire sub căprior (EC5 6.1.5), grindă continuă pe ancore la împingere / vânt și la ridicare (încovoiere oblică), forțele de calcul pe ancoră
- [x] Zăpada atârnată la streașină (CR 1-1-3 6.3), opțională
- [x] Tălpi sub popi (strivire ⊥ fibre)
- [x] Căpriori fixați pe pana intermediară (opțional): pana preia componenta orizontală, încovoiere oblică, forțele la capul popilor
- [x] Flambajul căpriorului: lungimi automate (între reazeme pe pantă, distanța dintre șipci), cu suprascriere
- [x] Vânt pe căprior: toate zonele F–J (presiune și suctiune) ca ipoteze exclusive, înfășurătoare prin combinațiile CR 0, transmise pe pane și popi
- [x] Vânt pe căprior cu zonele pe fâșii (F/G pe e/10 la streașină, J pe e/10 la coamă, e = min(b, 2h) din dimensiunile clădirii) și direcția θ = 90° (Tabel 4.4b)
- [x] Zăpadă aglomerată pe o singură apă (cazurile ii/iii) și vânt diferit pe cele două ape, la căpriorii articulați la coamă (la căpriorii pe pane apele sunt independente și cazul (i) e determinant)
- [x] Acoperiș în patru ape (bifă pe șarpanta pe scaune sau „+ Șarpantă în 4 ape”): fronturi cu pantă proprie,
      căpriori de colț încărcați cu reacțiunile ciungilor de pe ambele ape (pe acțiuni), ciungii calculați fiecare cu
      lungimea lui, căpriorul din mijlocul frontului, pana intermediară de pe front cu popii ei, popii din colțul penelor
      și de la capătul coamei; plan cu utilizarea elementelor, în breviar
- [x] Dolie (acoperiș în L / T, aripă cu aceeași pantă, dolia la 45° în plan): căpriorul de dolie încărcat cu ciungii de dolie
      de pe ambele ape, ciungii calculați fiecare, popii din colțul penelor și de la capătul coamei aripii; plan și breviar
- [x] Popul de coamă pe clești puțin deasupra penelor intermediare (scaun dublu cu pop central): cleștele prins de căpriori, cadru plan al scaunului (clește tirant N + M), popii intermediari și căpriorul scaunului reverificați, nodul clește–căprior verificat (EC5 cap. 8) cu forța din clește, forța de la căpriorul scaunului pe cosoroabă și pe ancoră
- [x] Vântul pe zonele acoperișului în patru ape (CR 1-1-4 Tabel 4.5, F … N): căpriori, ciungi (+ fâșiile L, J de lângă muchie), fronturi, contur generat
- [x] Dolie: zăpada aglomerată pe ciungii de dolie (μ2 la dolie, CR 1-1-3 5.3)
- [ ] Acoperiș în patru ape / dolie: încovoierea oblică a căpriorului de colț din vânt pe o singură apă, aripă cu altă pantă
- [x] Generarea automată a șarpantei pe un contur neregulat (coame, căpriori de colț, dolii la 45° după regulile de desen) — crate `wc-roofgen` (schelet drept, pante egale), plan + vedere 3D, breviar
- [x] Contur generat: pantă pe fiecare perete și frontoane (schelet drept ponderat), muchiile înclinate din interior calculate (porțiunea reală, ciungi acoperitori, pop la capătul de jos), căpriorul curent pe apa cea mai adâncă a fiecărei pante
- [ ] Contur generat: colțuri care nu sunt drepte (căpriorii de colț se calculează acum ca la colț drept), ciungii dintre dolie și muchia din interior cu lungimea lor reală
- [ ] Alte tipuri: mansardă

## Etapa 4 – ferme

- [x] Geometrie parametrică (crate `wc-truss`): ferme de acoperiș în două ape cu pop central, Fink / W,
      Howe și Pratt (număr de panouri ales), cu streașină; grinzi cu zăbrele cu tălpi paralele Pratt, Howe,
      Warren și Warren cu montanți
- [x] Model static pe `wc-statics`: tălpi continue în noduri și zăbrele articulate (sau toate nodurile
      articulate), talpa inferioară articulată la reazeme, articulație la coamă
- [x] Încărcări pe tălpi ca la căpriori: învelitoare (pe pantă), tavan pe talpa inferioară, greutate proprie,
      zăpadă CR 1-1-3 cazurile (i) și (ii), vânt CR 1-1-4 pe toate zonele și fâșiile (θ = 0° / 90°),
      încărcări suplimentare pe talpa superioară / inferioară (suprafață, liniare, porțiuni, concentrate)
- [x] Verificarea barelor în fiecare stație, pe toate combinațiile CR 0: întindere / compresiune cu
      încovoiere, flambaj (în plan = lungimea barei, din plan = distanța dintre legăturile laterale),
      deversarea tălpilor, forfecare
- [x] Săgeata fermei (talpa inferioară, kdef, ψ2; NB Tabel 7.3 „ferme”), reacțiunile de calcul (apăsare,
      ridicare, orizontal)
- [x] Interfață: arbore „Ferme”, desen cu utilizare / N / M pe combinație, tabel bare, verificări pe bară
- [x] Lunecarea în îmbinări la săgeată (Kser al grupurilor de tije din noduri, etapa 5)
- [ ] Vânt automat pe acoperiș plan (zonele F–I) pentru grinzile cu zăbrele
- [x] Fermă de mansardă (cameră între montanți, clește / grindă de tavan, talpa inferioară încovoiată de planșeu)
- [x] Ferme desenate în interfață: noduri și bare (cu mouse-ul sau în tabel), roluri, prinderi automate / articulate / rigide pe fiecare capăt; orice tip parametric poate fi folosit ca șablon
- [x] Oricâte reazeme pe ferma desenată (fix / simplu în orice nod), reacțiunile pe fiecare reazem
- [x] Fermă foarfecă (tălpi inferioare încrucișate, tavan înclinat, pop central)
- [ ] Șablon pentru ferme cu o apă (mono); se pot desena deja
- [ ] Ferma încărcată din pane (forțe concentrate în noduri din calculul penei)

## Etapa 5 – îmbinări (EC5 cap. 8)

- [x] Crate `wc-connections`: cuie netede / cu profil, șuruburi, buloane, dorni; My,Rk, fh,k (cu unghiul față de fibre, k90),
      modurile Johansen lemn-lemn (8.6, 8.7) și oțel-lemn (8.9–8.13, interpolare placă subțire / groasă), efectul de frânghie cu limitele 8.2.2(2)
- [x] nef (8.17 cuie, 8.34 buloane, interpolat după unghi), distanțele minime (Tabelele 8.2, 8.4, 8.5; 0,7 la cuie oțel-lemn)
- [x] Smulgere: cuie (8.23/8.24), șuruburi (8.38–8.40, forma 2004 fără A2), buloane (strivire sub șaibă 8.5.2 + ruperea tijei EN 1993-1-8),
      interacțiune axial + lateral (8.28/8.29)
- [x] Grup de tije cu N, V și M (moment polar), despicarea la forțe înclinate (8.1.4), Kser (Tabel 7.1), grosimi / pătrunderi minime
- [x] NP 005-2022 4.5.1: ierarhizarea cedării ductile față de cea fragilă (γRd = 1,2), opțională
- [x] Îmbinare independentă în interfață (eforturi pe acțiuni cu combinații CR 0 sau valori de calcul directe)
- [x] Ancorele cosoroabei (forfecare din împingere / vânt, smulgere la ridicare; betonul ca placă groasă)
- [x] Cleștii prinși de căpriori (simpli sau dubli)
- [x] Înnădirile căpriorilor: eclise pe pană, articulația Gerber (V, N, M = V·e), petrecere peste pană (grup cu momentul de pe reazem)
- [x] Nodurile fermelor: plăci de oțel pe ambele fețe cu cuie / șuruburi sau buloane; numărul de tije necesar pe fiecare bară,
      talpa continuă preia rezultanta zăbrelelor; lunecarea în săgeată
- [x] Schițe cotate pentru fiecare îmbinare: toate tijele, a1…a4, h, unghiul, plăcile, secțiunea cu planurile de forfecare
- [x] Ancore metalice de căprior (bandă perforată în Z, tip LK1–LK4) la cosoroabă și la pane: ridicarea din vânt, cuiele pe
      fiecare latură (oțel-lemn, placă subțire), întinderea benzii pe secțiunea netă (EN 1993-1-1 6.2.3)
- [x] Plăci multi-cui la nodurile fermelor (EC5 8.8; `wc-connections::punched`): ancorarea și placa pe linia îmbinării, cu proprietățile date de producător; lungimea plăcii aleasă pe fiecare bară
- [ ] Eclise din lemn / placaj la noduri
- [x] Ruperea în bloc și forfecarea în rând (EC5 Anexa A; `wc-connections::block`) la îmbinările cu plăci de oțel, la capetele barelor de fermă și în nodurile metalice
- [x] Fundații (`wc-foundation`, `woodcalc-core::foundation`): talpă izolată sau continuă pe reacțiunile calculate, presiuni convenționale (NP 112), ridicare, lunecare, ancore în beton pe grup (SR EN 1992-4); limitele verificate pe textul NP 112-2014 (tabelul I.5, I.14a, ω din tabelul E.1), cu aria comprimată după I.6.1.1 (3)
- [ ] Fundații: tasări, capacitate portantă pe parametrii terenului, armarea tălpii
- [ ] Îmbinări tradiționale (chertări), dacă e nevoie
- [x] Gruparea seismică CR 0 (G + AEd + ψ2·Q), kmod instantaneu; seism simplificat P100-1 pe căpriori / bare de fermă
      (c = γI,e·ag·β0·λ/q, F = c·(G + 0,4·S), AE+ / AE−); βsd = 0,8 la îmbinările disipative (DCM/DCH)
- [ ] Seism: γM pentru gruparea seismică la DCM/DCH (acum γM fundamental, acoperitor), spectrul complet cu T1,
      forțe seismice pe pereți (diafragme, NP 005 cap. 5) și pe cosoroabe din masa planșeului
- [x] Colțare, papuci de grindă, ancore, plăci perforate gata făcute: bibliotecă (geometrie + cuie), R_k din ETA pe direcții
      (lemn cu kmod/γM, oțel cu γM0), interacțiune liniară / pătratică, estimare EC5 din cuie unde lipsește ETA; în breviar
- [ ] Bibliotecă cu valorile ETA completate pentru produsele folosite curent (de la producător / furnizor)
- [ ] Plăci metalice custom (calcul de oțel, SR EN 1993-1-1 / 1-8): secțiune netă, strivirea găurilor, ruperea în bloc,
      voalarea / flambajul plăcii comprimate, sudurile

## Etapa 6 – pereți timberframe

- [x] Vânt pe pereți CR 1-1-4 Tabel 4.1 (zonele A–E, interpolare după h/d, cpe,1 / cpe,10, cpi +0,2 / −0,3),
      forța pe fațadă (cpe,D − cpe,E) pentru diafragme (`wc-loads::wall_wind`)
- [x] Montanți articulați la capete: compresiune + vânt ⊥ perete + excentricitatea încărcării, flambaj după axa tare
      pe toată înălțimea, axa slabă blocată de placare (NP 005 5.3.1.4) sau între rigidizări; toate zonele A–E ca
      ipoteze exclusive
- [x] Talpa superioară (încovoiere între montanți, forță concentrată de la căpriori / ferme rare) și strivirea
      tălpilor sub / peste montanți (EC5 6.1.5)
- [x] Goluri: buiandrug simplu rezemat (SLU, strivire pe reazem, săgeată), montanți scurți și întregi lângă gol
- [x] Încărcări pe talpa superioară luate direct dintr-o șarpantă pe scaune (cosoroaba) sau dintr-o fermă (reazemul),
      pe acțiuni; vântul pe acoperiș ca înfășurătoare (apăsare pentru montanți, ridicare pentru ancorare)
- [x] Plăci OSB/3 și placaj prinse cu cuie / șuruburi: fh,k (8.20 / 8.22), kmod (Tabel 3.1 din A1), kmod = √(k1·k2)
      (`wc-connections::panel`)
- [x] Diafragma (șaiba) EC5 9.2.4.2 metoda A: panourile pline dintre goluri, bi ≥ h/4, ci, ×1,2 pe margini, una sau
      două fețe; forța de ancorare Ft = Fv·h/b, montantul de capăt comprimat, ancorele tălpii (lunecare + vânt ⊥) și
      ancorajul la răsturnare (placă cu tije, EC5 cap. 8)
- [x] Reguli NP 005 5.3.1.2 (s ≤ 65 cm, minimum 45 mm), voalarea plăcii b_net/t ≤ 100, distanța tijelor pe margini
- [x] Diafragma metoda B (9.2.4.3 cu A1: s0 = 9,7·d/ρk în m, kd, ki,q din G și vântul net, ks, kn), plăci diferite
      pe cele două fețe (metoda A: 75% / 50% din fața slabă; metoda B: kn)
- [x] Talpă superioară dublă (straturi neîncleiate), căpriori / ferme deasupra montanților
- [x] Editor vizual al peretelui: montanți și goluri trase cu mouse-ul, cote între montanți, distanța de calcul = cea mai mare
- [ ] Plăci din gips-carton (după agrement)
- [ ] Pereți pe mai multe niveluri (încărcări de la planșee calculate, platform / balon), seism (NP 005 / P100-1)
- [x] Planșee ca diafragme, analiza simplificată EC5 9.2.3.2: tijele de pe marginile foilor, grinzile de margine, forța dusă la pereții de capăt (`floor::diaphragm`)
- [ ] Talpă superioară dublă (două rânduri suprapuse, cu înnădirile decalate) și opțiunea „căpriori / ferme peste montanți”
      (încărcarea trece direct în montant, fără încovoierea tălpii)

## Etapa 6b – panouri PAECO (cadru de lemn cu miez de paie, tencuit)

Agrementul PAECO dă doar geometria și încercări „fără cedare”; în calcul intră numai cadrul de lemn
(paiele și tencuiala nu se iau în considerare).

- [x] Pereți din module cu cadru dublu (față + spate), montanți dublați la îmbinările dintre module; încărcarea de sus
      pe fețe după excentricitate (½ + e/d), vântul ⊥ egal pe fețe, flambaj în plan între rigle
- [x] Regula NP 005 5.3.1.2(3) (s ≤ 65 cm) aplicată doar pereților placați
- [x] Forțele orizontale în plan, la alegere pe perete: fără diafragmă (le preiau alți pereți), diagonale de lemn în
      zig-zag în panourile de capăt (grindă cu zăbrele în consolă, prinderi cu șuruburi) sau benzi metalice în X;
      montanții panoului contravântuit, ancorele și ancorajul la răsturnare
- [x] Buiandrugi din module: grindă Vierendeel cu tălpi continue, noduri semi-rigide din șuruburi; opțional diagonale
      (Pratt / Howe)
- [x] Perete pe perete (cel mult 2 niveluri): reacțiunea și forța în plan a peretelui de sus trec pe cel de jos
- [x] Pereți de compartimentare: timberframe fără plăci, dulapi 50×200
- [x] Planșee: dulapi simpli sau panouri cu cadru dublu (fața de jos mai înaltă, dublată la îmbinări), SLU, săgeți,
      vibrații EC5 7.3.3; legătura cu peretele: rezemat pe panou sau prins la fața lui pe riglă de bordaj (cu prinderea)
- [x] Panouri de acoperiș PAECO: perechi de căpriori cu cadru dublu, cap în cap la coamă, clește jos (o față calculată)
- [x] Panouri de acoperiș și planșeu ca grinzi Vierendeel pe grosime (fețele = tălpi, traversele 50×50 = montanți, noduri semi-rigide din tije); bară echivalentă cu EI_ef calibrat pe cadrul exact
- [x] Greutatea paielor presate (densitate) pe tot panoul, la acțiunea permanentă
- [x] Clești „din perete în perete” (cota 0 = tirant între cosoroabe)
- [ ] Panou Vierendeel: calibrare pe schema reală (pereche de căpriori cu clește), nu pe grinda simplu rezemată; flambajul global al panoului comprimat
- [ ] Distanțele șuruburilor autoforante din ETA (a1, a3 reduse) ca bibliotecă

## Etapa 6c – clădirea în plan, pe niveluri

Pereții se desenează în plan pe fiecare nivel; programul generează din geometrie datele de calcul
ale fiecărui perete (verificările rămân cele din etapele 6 / 6b).

- [x] E1: niveluri (cotă, înălțime), pereți desenați pe axă (PAECO / compartimentare / timberframe), prindere la capete, pe axa altui perete și la grilă, goluri puse cu click pe perete, noduri colț / T / cruce (`wc-building`), utilizarea fiecărui perete colorată în plan
- [x] E2: planșee desenate în plan (click în cameră sau dreptunghi, direcția grinzilor), deschiderile găsite din pereții de reazem, reacțiunile transmise automat (capăt la fața panoului PAECO sau pe talpă, reazem intermediar, mai multe planșee pe același perete)
- [x] E4: pereții de la etaj rezemați automat pe cei de jos (avertisment pentru porțiunile fără perete dedesubt), seismul global cu direcțiile, lățimile planșeelor și înălțimea luate din plan
- [x] E4b: peretele de sus rezemat pe planșeu (perpendicular: forță pe fiecare grindă; paralel: grinda de sub el verificată separat), grinzi de lemn desenate în plan (pe ele stau pereți și reazemă planșee; reacțiunile ca forțe concentrate pe pereți, cu montanții de sub reazem și strivirea tălpilor), șarpanta / ferma legată de pereții de streașină ai ultimului nivel
- [x] E3: grinzi metalice în plan (crate `wc-steel`, SR EN 1993-1-1 + NA:2008): IPE / HEA / HEB / UPN / UPE,
  S235 / S275 / S355, clasa secțiunii (Tab. 5.2), M (6.2.5), V (6.2.6), M+V (6.2.8),
  flambaj prin încovoiere-răsucire 6.3.2.3 cu curbele și factorul f din NA (Mcr cu 3 factori),
  săgeți EN 1990 A1.4 (limite de proiect, implicit L/250 și L/300); reacțiunile pe pereți
- [x] grinzi metalice: țevi RHS / SHS / CHS (EN 10210-2), torsiunea la U (bimoment cu capete furcă),
  inima la forțe concentrate (EN 1993-1-5 cap. 6, fără rigidizări), capitol în breviar

## Etapa 7 – breviar de calcul ✅

- [x] Setări generale: firma, adresa, CUI, contact, logo, proiectantul și verificatorul (pentru toate proiectele)
- [x] Date de identificare pe proiect: obiectiv, beneficiar, amplasament, număr, fază, specialitate, dată
- [x] Breviar PDF (tipărire → „Salvează ca PDF”) și HTML: copertă cu logo și tabel de semnături, antet cu firma și proiectul,
      „Pagina X din Y” pe fiecare pagină
- [x] Selecția conținutului: elementele incluse, capitolele (date generale, sumar, diagrame, îmbinări, lista combinațiilor)
- [x] Nivel detaliat (relațiile EC5 cu valorile, rezistențele de calcul, diagramele M/V/N/săgeată, tabelul barelor, îmbinările complete)
      sau sumar (date de intrare, schema și utilizarea fiecărei verificări)
- [x] Date generale: normele, materialele folosite cu valorile caracteristice, acțiunile, zăpada și vântul, regulile CR 0
- [x] Export / import proiect (JSON)
- [ ] Relații de calcul și pentru verificările care nu au încă formula în bibliotecă (despicare, ancoraje, reguli de alcătuire)
- [ ] Salvare PDF direct, fără fereastra de tipărire (dialog nativ Tauri)

## Etapa 8 – cantități și vizualizare (la timpul lor)

- [x] Extras de materiale („Extras și planșe”): piese pe secțiuni și lungimi de debitare, m³, plăci, tije și conectori,
      în Excel cu formule (crate `wc-takeoff`); bucățile fiecărui element se aleg în fereastră
- [x] Planșe în PDF și DXF (crate `wc-drawing`): plan, elevații, vederi, axonometrii, liste de piese, detalii de îmbinare;
      cartușul și marginile se fac de utilizator (rânduri, celule, câmpuri), cu sigla din Setări
- [x] Export IFC4 / IFC2x3 (crate `wc-ifc`): piesele de lemn, cu marcă, secțiune și clasă, pe niveluri
- [x] Breviar „Scurt” (un tabel pe element) și imagini 3D alese din vederile aplicației
- [ ] Feronerie și plăci în IFC
- [ ] Axonometrie a șarpantei și a elementelor (în aplicație și în breviar)

## Etapa 9 – idei din cărți (pe rând)

Din *Structural Cross Sections* (Anwar & Najam, 2017) și *The Finite Element Method: Theory, Implementation, and
Applications* (Larson & Bengzon, 2013).

- [x] Secțiune generală din poligoane, cu mai multe materiale (secțiune transformată, n = E/E_ref), găuri, axe
      principale, tensiuni la încovoiere oblică (crate `wc-section`)
- [x] Grinzi îmbinate mecanic, EC5 Anexa B (metoda γ), K_ser / K_u, stările t = 0 și t = ∞ (crate `wc-ec5::jointed`);
      lățimea activă a plăcii (9.1.2, Tabel 9.1); OSB/3 după EN 12369-1
- [x] Planșeu din dulapi cu placă OSB prinsă cu tije, lucrând compus: SLU (placă, dulap, forfecare, tijă), săgeți cu
      fluaj pe materiale, vibrații cu (EI)_ef
- [x] Rezemare crestată (EC5 6.5.2, k_v) și torsiune (6.1.8), cu interacțiunea torsiune + forfecare (DIN EN 1995-1-1/NA)
- [x] Diagrama de interacțiune N–M (EC5 6.2.3, 6.2.4, 6.3.2, 6.3.3) în interfață și în breviar
- [x] Lungimea de flambaj din condițiile de capăt (β) și lungimea efectivă la deversare din EC5 Tabel 6.1
- [x] Elemente finite: netezirea tensiunilor (proiecție L2) și estimatorul de eroare ZZ la placa 2D din nod
- [x] Elemente finite: estimatorul ZZ și tensiunea netezită la plăcile shell 3D, rafinare adaptivă (ochiul înjumătățit
      pe plăcile cu ZZ > 15%, opțional)
- [ ] (opțional) Triunghiuri pătratice T6 la placa 2D și la lemnul din jurul tijelor; la shell, DKT rămâne cu 3 noduri
- [x] Analiză modală: f₁ și modurile sub 40 Hz din modelul de placă ortotropă, perioada T₁ a clădirii (C_t·H^(3/4) și 2π√(m/K))
- [x] Newton în loc de iterația secantă la lunecarea tijelor din nod (tangenta tijelor plafonate + căutare liniară, secanta rămâne rezervă); contactul și betonul sunt deja set activ; plasticitatea plăcii rămâne secantă (tangenta perfect plastică e singulară)
- [x] Teste de convergență în norma energetică pentru elementele finite (CST oțel și lemn ortotrop: ordinul 1; DKT: ordinul 1 în energie, 2 la săgeată)

## Etapa 10 – modelare 3D, după comparația cu SCIA, AxisVM și FEM-Design

- [x] Elemente continue: barele coliniare legate rigid se verifică împreună; flambajul, deversarea și săgeata între nodurile ținute lateral (EC5 9.2.5.2), nu între toate nodurile (`structure3d::elements`)
- [x] Reazeme elastice și reazeme care nu țin la smulgere, bare doar comprimate
- [x] Goluri și încărcări parțiale pe suprafețe, forțe concentrate pe suprafețe
- [x] Panouri OSB / placaj în 3D: rigiditate la forfecare cu lunecarea tijelor, verificările EC5 9.2 (`structure3d::panels`)
- [x] Vânt pe zonele CR 1-1-4 în structura 3D (`structure3d::climate`): tipul acoperișului recunoscut din suprafețe, patru direcții, construcții închise (Tabel 4.1–4.5, presiune interioară, latură cu goluri dominante) și copertine (Tabel 4.6 / 4.7, o parte încărcată, frecare, vânt pe barele descoperite)
- [x] Vântul pe fața de jos a streșinilor în structura 3D (`structure3d::overhang`): presiunea zonei de perete alăturate (CR 1-1-4 4.2.1(4)), lățimea dedusă din pereți și reazeme sau dată; la fel în calculul 2D al șarpantei și al fermei (`roof::EaveWind`)
- [x] Zăpadă aglomerată în structura 3D: 0,5·μ1 pe o apă, dolii (μ2), lângă construcții mai înalte și parapete (CR 1-1-3 5.3, 5.5, 6.1)
- [x] Ordinul 2 cu imperfecțiunea de înclinare (EC5 5.4.4) pe fiecare combinație SLU și factorul critic α_cr (`wc-frame3d::second_order`)
- [x] Seism din masa modelului 3D: forțe laterale echivalente pe X și Y, 1,0 + 0,3, excentricitate accidentală (P100-1 4.5.3.2)
- [x] Fundal de la arhitect sub structura 3D (`frontend/src/lib/backdrop`): plan DXF (blocuri, arce, cote, texte; zona și reperul alese la import) sau model IFC (web-ifc), cu prindere pe linii, așezare prin puncte, straturi și niveluri
- [x] Plan de secțiune în vederea 3D (`section3d.ts`): pe X / Y / Z, prin două puncte sau felie la planul de lucru, cu fețele tăiate; se salvează în vederi
- [x] Tabel lângă modelul 3D (noduri, bare, încărcări), cu copiere / lipire din Excel, modificare în bloc și structură construită dintr-o listă (`structureTable.ts`, `StructureTable.svelte`)
- [x] Goluri care taie barele, cu juguri de bordaj, bare scurte laterale și margini dublate (`openingFrame.ts`)
- [x] Streașină la acoperișurile în patru ape, cu dolii și pe contur trecute în 3D (`structure3d::faces::eave_tips`)
- [x] Selecția barelor după proprietăți și vederi salvate (camera și barele ascunse)
- [x] Pereți timberframe, compartimentări, panouri PAECO de perete, planșeu și acoperiș desenate în Model 3D (`structureShell.ts`, `structure3d::walls`):
      elemente normale ale proiectului, legate de structură; barele reazemă pe pereți și le dau reacțiunile, panourile încarcă pereții sau grinzile de sub ele
- [x] Piesele peretelui în Model 3D (`wallPieces.ts`): dublu click deschide peretele pe piese și arată verificarea celei alese (montanți, tălpi, buiandrugi, șipci, diagonale), „Pereți: ca piese” le arată la toți; „Creează toate îmbinările” și din fila „Model 3D”
- [x] Interfața Model 3D pe toată fereastra (`frontend/src/lib/model/`): bară de pictograme cu grupe și explicații, opțiunile uneltei peste model, acțiuni lângă selecție, căutare de comenzi (Spațiu sau Ctrl+K), un singur panou în dreapta (proprietăți și verificări EC5), bară de stare jos. O comandă nouă se adaugă în `commands.ts`
- [x] Rigiditatea reală a pereților în planul lor în modelul cu bare: resorturi din placă și lunecarea tijelor (`wall::racking`, `structure3d::walls`); pereții oblici și cei marcați „rigid” rămân rigizi
- [x] Ordinul 2 cu rigiditățile de calcul E_mean/γM, G_mean/γM, K_u/γM (EC5 2.2.2(3), 2.4.1)
- [x] Rezultate pe ipoteze de încărcare și pe combinații SLS, reacțiuni și deplasări pe fiecare caz, export CSV
- [x] Ipotezele de calcul ale modelului, în Rezultate și în breviar (`structure3d::assumptions`)
- [x] Bare din profile de oțel în structura 3D, verificate după SR EN 1993-1-1 (6.2, 6.3.1, 6.3.2, 6.3.3 cu Anexa B; `wc-steel::member`)
- [ ] Oțel în 3D: secțiuni de clasa 4, coeficienți C_m reali (acum 1,0), îmbinări oțel–lemn, profilele în planșe și IFC
- [x] Scenarii automate pentru fila Model 3D (`frontend/scenarios`), opțiunile uneltelor într-un singur obiect (`modelOptions.svelte.ts`)
- [x] Stâlpi din 2–4 piese distanțate, cu fururi lipite, cuie sau buloane (EC5 Anexa C.3; `wc-ec5::spaced`, `structure3d::spaced`)
- [x] Piese alăturate prinse cu cuie, șuruburi sau buloane (EC5 Anexa C.2 și Anexa B; `wc-ec5::joined`), cu rigiditatea lor reală în structura 3D și verificarea tijelor
- [x] Piese distanțate în îmbinări, cu golul real (`wc-nodes::plies`): grinda trece printre piesele stâlpului sau le cuprinde, cu buloane prin tot
- [ ] Restul Anexei C: plăcuțe în loc de fururi (C.3), stâlpi cu zăbrele (C.4)
- [ ] Piese distanțate în calculul 3D al nodului (acum: calculul plan)
- [ ] Zone de vânt pentru acoperișuri cu dolii sau mai mult de patru ape (acum: zonele de la patru ape pe fiecare apă); orografie

## Etapa 11 – dimensionare, variante și șabloane

- [x] Alegerea automată a secțiunilor sub un prag de utilizare, din liste de dimensiuni editabile (crate `wc-sizing`,
      `woodcalc-core::sizing`): elemente simple, șarpante, ferme, pereți, planșee, structuri 3D; îmbinările se raportează separat
- [x] Comparație de variante: interax × clasă de lemn × secțiuni (automate sau scrise de mână), cu utilizarea, m³ și m³/m²
- [x] Șabloane 3D noi: terasă, carport cu o apă, mansardă cu pante frânte (`structure3d::library`)
- [x] Șabloanele utilizatorului, pe calculator, cu export / import
- [x] Dimensionarea îmbinărilor odată cu secțiunile (`sizing::joints`): numărul de tije pe rând la clești, eclise, petrecere, coamă și capetele diagonalelor
- [ ] Dimensionarea îmbinărilor din lista „Îmbinări” și a celor create din Model 3D
