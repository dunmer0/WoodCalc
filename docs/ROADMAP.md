# WoodCalc – roadmap

Calcul simplificat al elementelor din lemn (fără elemente finite), conform
SR EN 1995-1-1:2004 + A1:2008 + AC:2006 + NB:2008, NP 005-2022 și CR 0-2012.

## Decizii

- Zăpada și vântul se introduc de utilizator (s_k, q_b sau încărcări pe element);
  aplicația calculează doar coeficienții. Fără zonare CR 1-1-3 / CR 1-1-4.
- Combinațiile după CR 0-2012. kmod se ia după acțiunea de durata cea mai scurtă din combinație.
- Calcul static simplificat: formule de bară și metoda deplasărilor pe bare 2D.
- Ordinea: elemente individuale în nucleu, apoi compunerea lor în modele parametrice.
- Ordinea etapelor (Catalin, 2026-12-17): întâi închidem șarpanta, apoi fermele (de acoperiș și grinzi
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
- [ ] Aglomerări de zăpadă la acoperișuri cu mai multe deschideri / lângă obstacole sau clădiri mai înalte (μ2, μ3 …); nu apar la acoperișul simplu în două ape
- [x] Vânt CR 1-1-4/2012: qp(z) din qb și categoria de teren, γIw, cpe pe zone F–J (acoperiș cu una/două pante, cpe,1/cpe,10 după arie), cpi +0,2/−0,3, aplicat automat ca W+ / W−
- [ ] Vânt: direcția θ = 90°, pereți verticali (zonele A–E, pentru stâlpii de timberframe), orografie, presiune interioară cu deschidere dominantă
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
- [ ] Alte tipuri: mansardă, acoperiș în patru ape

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
- [ ] Lunecarea în îmbinări la săgeată (cu rigiditățile Kser din etapa 5)
- [ ] Vânt automat pe acoperiș plan (zonele F–I) pentru grinzile cu zăbrele
- [x] Fermă de mansardă (cameră între montanți, clește / grindă de tavan, talpa inferioară încovoiată de planșeu)
- [x] Ferme desenate în interfață: noduri și bare (cu mouse-ul sau în tabel), roluri, prinderi automate / articulate / rigide pe fiecare capăt; orice tip parametric poate fi folosit ca șablon
- [ ] Șabloane pentru ferme cu o apă (mono) și cu talpă inferioară ridicată (foarfecă); se pot desena deja
- [ ] Ferma încărcată din pane (forțe concentrate în noduri din calculul penei)

## Etapa 5 – îmbinări (EC5 cap. 8)

- [ ] Cuie, șuruburi, buloane, tije: capacitatea pe tijă (Johansen), nef, distanțe minime
- [ ] Înnădirile căpriorilor: petrecere/eclise peste pană (moment + forfecare), îmbinarea Gerber (forfecare)
- [ ] Ancorele cosoroabei (forfecare și smulgere, cu forțele din calculul șarpantei)
- [ ] Nodurile fermelor: plăci metalice, eclise de lemn / placaj, buloane
- [ ] Îmbinări lemn-lemn și lemn-oțel
- [ ] Îmbinări tradiționale (chertări), dacă e nevoie
- [ ] Cerințele NP 005-2022 pentru zone seismice

## Etapa 6 – pereți timberframe

- [ ] Montanți (compresiune + vânt, flambaj), buiandrugi, tălpi (compresiune ⊥ fibre)
- [ ] Vânt pe pereți (zonele A–E, h/d)

## Etapa 7 – raport

- [ ] Raport de calcul PDF cu formule, referințe și scheme
- [ ] Export / import proiect
