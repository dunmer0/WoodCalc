//! Oprirea calculelor lungi la cererea utilizatorului.
//!
//! Interfața dă fiecărui calcul un număr de ordine, crescător în timp. La „Oprește” cere
//! oprirea tuturor calculelor cu numărul sub o valoare ([`stop_before`]): a celor în lucru și
//! a celor care încă își așteaptă rândul, nu și a celor cerute după aceea. Un calcul al cărui
//! rezultat nu mai interesează (pagina a pornit altul, cu date mai noi) se oprește singur, după
//! numărul lui ([`stop`]).
//!
//! Un calcul pornit prin [`scope`] primește un martor ([`Token`]) cu numărul lui. Calculele
//! lungi întreabă din loc în loc ([`point`]) dacă au fost oprite și, dacă da, ies din adâncime
//! cu semnalul [`Cancelled`], prins acolo unde a fost deschis calculul.
//!
//! Fără număr de ordine (teste, apeluri directe ale funcțiilor de calcul) nimic nu se oprește.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};

static STOP_BEFORE: AtomicU64 = AtomicU64::new(0);
/// Calculele oprite unul câte unul, până se încheie.
static STOPPED: Mutex<Vec<u64>> = Mutex::new(Vec::new());
/// Câte sunt în [`STOPPED`]: de obicei niciunul, și atunci lista nu se mai deschide.
static STOPPED_LEN: AtomicUsize = AtomicUsize::new(0);

fn stopped() -> MutexGuard<'static, Vec<u64>> {
    STOPPED.lock().unwrap_or_else(|e| e.into_inner())
}

fn keep(list: &mut Vec<u64>, wanted: impl Fn(u64) -> bool) {
    list.retain(|&t| wanted(t));
    STOPPED_LEN.store(list.len(), Ordering::SeqCst);
}

thread_local! {
    static CURRENT: Cell<Token> = const { Cell::new(Token(None)) };
}

/// Oprește calculele cu numărul de ordine mai mic decât `ticket`.
pub fn stop_before(ticket: u64) {
    let limit = STOP_BEFORE.fetch_max(ticket, Ordering::SeqCst).max(ticket);
    keep(&mut stopped(), |t| t >= limit);
}

/// Oprește calculele cu numerele de ordine date, fie că sunt în lucru sau își așteaptă rândul.
pub fn stop(tickets: &[u64]) {
    let mut list = stopped();
    list.extend(tickets);
    let limit = STOP_BEFORE.load(Ordering::SeqCst);
    keep(&mut list, |t| t >= limit);
}

/// Martorul unui calcul. Se poate da mai departe firelor de lucru ale calculului.
#[derive(Debug, Clone, Copy)]
pub struct Token(Option<u64>);

impl Token {
    /// S-a cerut oprirea calculului.
    pub fn cancelled(self) -> bool {
        self.0.is_some_and(|ticket| {
            ticket < STOP_BEFORE.load(Ordering::Relaxed)
                || (STOPPED_LEN.load(Ordering::Relaxed) > 0 && stopped().contains(&ticket))
        })
    }

    /// Iese din calcul dacă s-a cerut oprirea.
    pub fn point(self) {
        if self.cancelled() {
            // fără mesaj de panică: e o ieșire cerută, nu o greșeală
            std::panic::resume_unwind(Box::new(Cancelled));
        }
    }
}

/// Semnalul cu care iese un calcul oprit. Îl recunoaște cel care a deschis calculul
/// (`catch_unwind`, apoi `is::<Cancelled>()`).
#[derive(Debug)]
pub struct Cancelled;

/// Rulează `f` ca pe calculul cu numărul de ordine `ticket`; fără număr, nu poate fi oprit.
pub fn scope<T>(ticket: Option<u64>, f: impl FnOnce() -> T) -> T {
    /// Pune la loc martorul dinainte și când `f` iese prin oprire.
    struct Restore(Token);
    impl Drop for Restore {
        fn drop(&mut self) {
            let done = CURRENT.with(|c| c.replace(self.0));
            // calculul s-a încheiat: cererea de oprire a lui nu mai are ce opri
            if let (Some(ticket), true) = (done.0, STOPPED_LEN.load(Ordering::SeqCst) > 0) {
                keep(&mut stopped(), |t| t != ticket);
            }
        }
    }
    let _restore = Restore(CURRENT.with(|c| c.replace(Token(ticket))));
    f()
}

/// Martorul calculului în lucru pe firul acesta.
pub fn token() -> Token {
    CURRENT.with(Cell::get)
}

/// Iese din calculul în lucru pe firul acesta dacă s-a cerut oprirea.
pub fn point() {
    token().point();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    // un singur test: pragul de oprire e comun tuturor firelor
    #[test]
    fn a_request_stops_the_calculations_asked_before_it() {
        // fără număr de ordine nimic nu se oprește
        stop_before(10);
        point();
        scope(None, point);

        // calculul 12 merge până vine cererea
        let first = catch_unwind(AssertUnwindSafe(|| {
            scope(Some(12), || {
                point();
                stop_before(13);
                point();
                unreachable!("calculul trebuia să se oprească");
            })
        }));
        assert!(first.unwrap_err().is::<Cancelled>());
        // martorul dinainte a fost pus la loc
        assert!(!token().cancelled());

        // cel care își aștepta rândul se oprește de la primul pas
        let late = catch_unwind(|| scope(Some(11), point));
        assert!(late.unwrap_err().is::<Cancelled>());

        // cel cerut după oprire merge până la capăt, și o cerere mai veche nu îl atinge
        let done = scope(Some(13), || {
            stop_before(5);
            point();
            7
        });
        assert_eq!(done, 7);

        // firele de lucru văd cererea prin martorul primit
        scope(Some(20), || {
            let t = token();
            assert!(!t.cancelled());
            stop_before(21);
            let seen = std::thread::spawn(move || t.cancelled()).join().unwrap();
            assert!(seen);
        });

        // oprirea unui singur calcul nu le atinge pe celelalte
        stop(&[31, 33]);
        scope(Some(32), point);
        let one = catch_unwind(|| scope(Some(31), point));
        assert!(one.unwrap_err().is::<Cancelled>());
        // cererea se uită odată cu calculul ei, iar cea rămasă la oprirea generală
        assert_eq!(*stopped(), [33]);
        stop_before(40);
        assert!(stopped().is_empty());
        assert_eq!(STOPPED_LEN.load(Ordering::SeqCst), 0);
        // o cerere pentru un calcul deja oprit de pragul general nu se mai ține minte
        stop(&[35]);
        assert!(stopped().is_empty());
    }
}
