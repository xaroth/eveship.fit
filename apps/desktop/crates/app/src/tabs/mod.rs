//! The fits that are open, each in a tab of its own.

pub mod row;

use fitting::{Fit, History, Simulation};

/// How many closed ones can be opened again.
const MOST_CLOSED: usize = 25;

/// Without a fit in its history, it is an empty one.
#[derive(Default)]
pub struct Tab {
    pub id: usize,
    /// Nothing while it is hidden and what it was calculated with is gone.
    pub simulation: Option<Simulation>,
    pub history: History,
}

impl Tab {
    pub fn fit(&self) -> Option<&Fit> {
        self.history.get(self.history.position())
    }
}

/// Never without a tab.
pub struct Tabs {
    all: Vec<Tab>,
    active: usize,
    /// With where they were, the last one closed at the end.
    closed: Vec<(usize, Tab)>,
    next_id: usize,
}

impl Default for Tabs {
    fn default() -> Self {
        Self { all: vec![Tab::default()], active: 0, closed: Vec::new(), next_id: 1 }
    }
}

impl Tabs {
    pub fn all(&self) -> &[Tab] {
        &self.all
    }

    pub fn active(&self) -> &Tab {
        &self.all[self.active]
    }

    pub fn active_mut(&mut self) -> &mut Tab {
        &mut self.all[self.active]
    }

    fn position(&self, id: usize) -> Option<usize> {
        self.all.iter().position(|tab| tab.id == id)
    }

    fn empty(&mut self) -> Tab {
        self.next_id += 1;
        Tab { id: self.next_id - 1, ..Tab::default() }
    }

    /// Adds an empty one at the end, and shows it.
    pub fn add(&mut self) {
        let tab = self.empty();
        self.all.push(tab);
        self.active = self.all.len() - 1;
    }

    pub fn show(&mut self, id: usize) {
        self.active = self.position(id).unwrap_or(self.active);
    }

    /// Shows the one at a place, if there is one.
    pub fn show_at(&mut self, index: usize) {
        if index < self.all.len() {
            self.active = index;
        }
    }

    pub fn show_last(&mut self) {
        self.active = self.all.len() - 1;
    }

    /// Shows the next one, or the one before, around the ends.
    pub fn step(&mut self, back: bool) {
        let count = self.all.len();
        self.active = (self.active + if back { count - 1 } else { 1 }) % count;
    }

    /// Of the active one, what is right of it is shown next, or else what is left of it.
    pub fn close(&mut self, id: usize) {
        let Some(index) = self.position(id) else { return };
        let mut tab = self.all.remove(index);
        if tab.fit().is_some() {
            tab.simulation = None;
            if self.closed.len() == MOST_CLOSED {
                self.closed.remove(0);
            }
            self.closed.push((index, tab));
        }
        if self.all.is_empty() {
            let tab = self.empty();
            self.all.push(tab);
        } else if index < self.active || self.active == self.all.len() {
            self.active -= 1;
        }
    }

    /// Opens the last closed one where it was, and shows it. It takes the place of a lone empty one, which is there only
    /// because all were closed.
    pub fn reopen(&mut self) {
        let Some((index, tab)) = self.closed.pop() else { return };
        if self.all.len() == 1 && self.active().fit().is_none() {
            self.all.clear();
        }
        self.active = index.min(self.all.len());
        self.all.insert(self.active, tab);
    }

    /// Moves one to before the one that is now at `to`, or to the end.
    pub fn move_to(&mut self, id: usize, to: usize) {
        let Some(from) = self.position(id) else { return };
        let active = self.active().id;
        let tab = self.all.remove(from);
        self.all.insert(if from < to { to - 1 } else { to }, tab);
        self.show(active);
    }

    /// Has those that are hidden calculated again once they are shown.
    pub fn outdate_hidden(&mut self) {
        for (index, tab) in self.all.iter_mut().enumerate() {
            if index != self.active {
                tab.simulation = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use fitting::empty_fit;

    use super::*;

    /// With a ship in each, by which they are told apart; 0 is an empty one.
    fn tabs(ships: &[i32]) -> Tabs {
        let mut tabs = Tabs::default();
        for (index, &ship) in ships.iter().enumerate() {
            if index > 0 {
                tabs.add();
            }
            if ship != 0 {
                tabs.active_mut().history.push(empty_fit(ship));
            }
        }
        tabs
    }

    fn ships(tabs: &Tabs) -> Vec<i32> {
        tabs.all().iter().map(|tab| tab.fit().map_or(0, |fit| fit.ship.type_id)).collect()
    }

    fn shown(tabs: &Tabs) -> i32 {
        tabs.active().fit().map_or(0, |fit| fit.ship.type_id)
    }

    fn close(tabs: &mut Tabs, index: usize) {
        tabs.close(tabs.all()[index].id);
    }

    #[test]
    fn closing_shows_a_neighbour() {
        let mut tabs = tabs(&[1, 2, 3, 4]);
        close(&mut tabs, 0);
        assert_eq!((ships(&tabs), shown(&tabs)), (vec![2, 3, 4], 4));
        tabs.show_at(1);
        close(&mut tabs, 1);
        assert_eq!((ships(&tabs), shown(&tabs)), (vec![2, 4], 4));
        close(&mut tabs, 1);
        assert_eq!((ships(&tabs), shown(&tabs)), (vec![2], 2));
        close(&mut tabs, 0);
        assert_eq!((ships(&tabs), shown(&tabs)), (vec![0], 0));
        close(&mut tabs, 0);
        assert_eq!(ships(&tabs), [0]);
    }

    #[test]
    fn opens_closed_ones_again_where_they_were() {
        let mut tabs = tabs(&[1, 2, 0, 3]);
        tabs.active_mut().history.push(empty_fit(4));
        close(&mut tabs, 3);
        close(&mut tabs, 2);
        close(&mut tabs, 0);
        assert_eq!(ships(&tabs), [2]);
        tabs.reopen();
        assert_eq!((ships(&tabs), shown(&tabs)), (vec![1, 2], 1));
        tabs.reopen();
        assert_eq!((ships(&tabs), shown(&tabs)), (vec![1, 2, 4], 4));
        assert_eq!(tabs.active().history.len(), 2);
        tabs.reopen();
        assert_eq!(ships(&tabs), [1, 2, 4]);

        for _ in 0..3 {
            close(&mut tabs, 0);
        }
        tabs.reopen();
        assert_eq!(ships(&tabs), [4]);
    }

    #[test]
    fn keeps_a_number_of_closed_ones() {
        let all: Vec<i32> = (1..=30).collect();
        let mut tabs = tabs(&all);
        for _ in &all {
            close(&mut tabs, 0);
        }
        for _ in &all {
            tabs.reopen();
        }
        assert_eq!(tabs.all().len(), MOST_CLOSED);
        assert!(!ships(&tabs).contains(&5));
    }

    #[test]
    fn moves_and_steps() {
        let mut tabs = tabs(&[1, 2, 3]);
        tabs.step(false);
        assert_eq!(shown(&tabs), 1);
        tabs.step(true);
        assert_eq!(shown(&tabs), 3);
        let first = tabs.all()[0].id;
        for (to, expected) in [(2, [2, 1, 3]), (3, [2, 3, 1]), (3, [2, 3, 1]), (1, [2, 1, 3]), (0, [1, 2, 3])] {
            tabs.move_to(first, to);
            assert_eq!((ships(&tabs), shown(&tabs)), (expected.to_vec(), 3));
        }
        tabs.show_at(7);
        assert_eq!(shown(&tabs), 3);
    }
}
