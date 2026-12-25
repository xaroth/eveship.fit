use esf_dogma_engine::Fit;

const LIMIT: usize = 25;

/// The fits an open fit has been, oldest first.
#[derive(Default)]
pub struct History {
    fits: Vec<Fit>,
    position: usize,
}

impl History {
    pub fn len(&self) -> usize {
        self.fits.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fits.is_empty()
    }

    pub fn position(&self) -> usize {
        self.position
    }

    pub fn get(&self, position: usize) -> Option<&Fit> {
        self.fits.get(position)
    }

    /// Adds a fit at the end, also after going back; one that is already in here becomes the current one instead.
    pub fn push(&mut self, fit: Fit) {
        if let Some(known) = self.fits.iter().position(|one| is_same(one, &fit)) {
            self.position = known;
            return;
        }
        self.fits.push(fit);
        if self.fits.len() > LIMIT {
            self.fits.remove(0);
        }
        self.position = self.fits.len() - 1;
    }

    pub fn go_to(&mut self, position: usize) -> Option<&Fit> {
        let fit = self.fits.get(position)?;
        self.position = position;
        Some(fit)
    }
}

/// The engine's types cannot be compared.
pub fn is_same(a: &Fit, b: &Fit) -> bool {
    let value = |fit| serde_json::to_value(fit).expect("a fit has only plain values");
    value(a) == value(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::empty_fit;

    #[test]
    fn goes_back_to_a_fit_it_knows() {
        let mut history = History::default();
        for ship in [1, 2, 3, 1] {
            history.push(empty_fit(ship));
        }
        assert_eq!((history.len(), history.position()), (3, 0));
        history.push(empty_fit(4));
        assert_eq!((history.len(), history.position()), (4, 3));
        for ship in 5..100 {
            history.push(empty_fit(ship));
        }
        assert_eq!((history.len(), history.position()), (LIMIT, LIMIT - 1));
    }
}
