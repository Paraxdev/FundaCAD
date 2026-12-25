// Added by FundaCAD.
/// Failed recoveries in a row before the kept instance is given up.
const TRIES: u32 = 10;
/// Instances made after the first one, so a process holds at most four.
const MORE: usize = 3;

/// One graphics instance handed out again and again, none of them ever dropped. A new one is made only when
/// recovering with the kept one keeps failing, since a driver replaced under a running app leaves it unusable.
pub struct KeptInstance<T> {
    kept: Option<T>,
    given_up: Vec<T>,
    failed: u32,
}

impl<T: Clone> KeptInstance<T> {
    pub const fn new() -> Self {
        Self { kept: None, given_up: Vec::new(), failed: 0 }
    }

    pub fn get(&mut self, make: impl FnOnce() -> T) -> T {
        self.kept.get_or_insert_with(make).clone()
    }

    pub fn recovery_failed(&mut self) {
        self.failed += 1;
        if self.failed >= TRIES && self.given_up.len() < MORE {
            self.given_up.extend(self.kept.take());
            self.failed = 0;
        }
    }

    pub fn recovered(&mut self) {
        self.failed = 0;
    }
}
