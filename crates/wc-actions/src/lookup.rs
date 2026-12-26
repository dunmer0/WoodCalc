//! Găsirea unei acțiuni într-o listă și adăugarea ei dacă lipsește. Calculele își construiesc
//! lista de acțiuni din mai multe surse (proiect, acoperiș, pereți), după aceleași reguli.

use std::collections::VecDeque;

use crate::{Action, ActionKind};

/// Poziția acțiunii cu același nume și același fel ca `a`.
pub fn position_like(actions: &[Action], a: &Action) -> Option<usize> {
    actions
        .iter()
        .position(|x| x.name == a.name && x.kind == a.kind)
}

/// Poziția acțiunii cu numele dat.
pub fn position_named(actions: &[Action], name: &str) -> Option<usize> {
    actions.iter().position(|x| x.name == name)
}

/// Poziția acțiunii cu același nume și același fel ca `a`; dacă lipsește, o adaugă la sfârșit.
pub fn like_or_add(actions: &mut Vec<Action>, a: &Action) -> usize {
    position_like(actions, a).unwrap_or_else(|| push(actions, a.clone()))
}

/// Poziția acțiunii cu același nume ca `a`; dacă lipsește, o adaugă la sfârșit.
pub fn named_or_add(actions: &mut Vec<Action>, a: &Action) -> usize {
    position_named(actions, &a.name).unwrap_or_else(|| push(actions, a.clone()))
}

/// Poziția primei acțiuni de felul `kind`; dacă nu există, adaugă una cu numele `name`.
pub fn kind_or_add(actions: &mut Vec<Action>, kind: ActionKind, name: &str) -> usize {
    actions
        .iter()
        .position(|a| a.kind == kind)
        .unwrap_or_else(|| push(actions, Action::new(name, kind)))
}

fn push(actions: &mut Vec<Action>, a: Action) -> usize {
    actions.push(a);
    actions.len() - 1
}

/// Acțiunile de vânt pentru cazurile de vânt generate (zone, direcții). Întâi se refolosesc, în
/// ordine, acțiunile de vânt deja existente (primesc numele cazului); apoi se adaugă altele noi.
/// Toate stau în același grup exclusiv: al primei acțiuni de vânt sau „vânt”.
pub struct WindSlots {
    group: String,
    free: VecDeque<usize>,
}

impl WindSlots {
    pub fn new(actions: &[Action]) -> Self {
        let wind = || {
            actions
                .iter()
                .enumerate()
                .filter(|(_, a)| a.kind == ActionKind::Wind)
        };
        WindSlots {
            group: wind()
                .next()
                .and_then(|(_, a)| a.exclusive_group.clone())
                .unwrap_or_else(|| "vânt".into()),
            free: wind().map(|(i, _)| i).collect(),
        }
    }

    /// Acțiunea pentru cazul cu numele `name`.
    pub fn take(&mut self, name: String, actions: &mut Vec<Action>) -> usize {
        match self.free.pop_front() {
            Some(i) => {
                actions[i].name = name;
                actions[i].exclusive_group = Some(self.group.clone());
                i
            }
            None => push(
                actions,
                Action::new(&name, ActionKind::Wind).in_group(&self.group),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_needs_the_same_name_and_kind() {
        let mut list = vec![Action::new("S", ActionKind::Snow)];
        assert_eq!(
            like_or_add(&mut list, &Action::new("S", ActionKind::Snow)),
            0
        );
        assert_eq!(
            like_or_add(&mut list, &Action::new("S", ActionKind::Wind)),
            1
        );
        assert_eq!(
            named_or_add(&mut list, &Action::new("S", ActionKind::Permanent)),
            0
        );
        assert_eq!(kind_or_add(&mut list, ActionKind::Wind, "V"), 1);
        assert_eq!(kind_or_add(&mut list, ActionKind::Permanent, "G"), 2);
        assert_eq!(list[2].name, "G");
    }

    #[test]
    fn wind_slots_reuse_existing_actions_first() {
        let mut list = vec![
            Action::new("G", ActionKind::Permanent),
            Action::new("V", ActionKind::Wind).in_group("vânt A"),
        ];
        let mut slots = WindSlots::new(&list);
        assert_eq!(slots.take("F".into(), &mut list), 1);
        assert_eq!(slots.take("G+".into(), &mut list), 2);
        assert_eq!(list[1].name, "F");
        assert_eq!(list[2].exclusive_group.as_deref(), Some("vânt A"));
    }
}
