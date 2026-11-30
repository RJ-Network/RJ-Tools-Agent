//! Which entry did a "download finished" event end? The engine reports a URL and, only sometimes, a file.

use crate::policy::same_file;
use std::path::{Path, PathBuf};

/// Running downloads of one URL in one panel.
#[derive(Debug, Default)]
pub struct Running {
    items: Vec<(u64, PathBuf)>,
    /// Failures reported without a file while several downloads were running: one of them failed, unknown which.
    unknown_failures: usize,
}

impl Running {
    pub fn start(&mut self, id: u64, file: PathBuf) {
        self.items.push((id, file));
    }

    /// Returns `(id, success)` for every download whose outcome is now certain.
    pub fn finish(&mut self, file: Option<&Path>, success: bool) -> Vec<(u64, bool)> {
        let mut ended = vec![];
        if let Some(index) = file.and_then(|f| self.items.iter().position(|(_, target)| same_file(target, f))) {
            ended.push((self.items.remove(index).0, success));
        } else if self.items.len() == 1 && self.unknown_failures == 0 {
            ended.push((self.items.remove(0).0, success));
        } else if !success {
            self.unknown_failures += 1; // do not guess: successes will claim their own file first
        }
        // As many unexplained failures as downloads left: all of those failed.
        if self.unknown_failures > 0 && self.unknown_failures >= self.items.len() {
            ended.extend(self.items.drain(..).map(|(id, _)| (id, false)));
            self.unknown_failures = 0;
        }
        ended
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two() -> Running {
        let mut r = Running::default();
        r.start(1, PathBuf::from("C:\\d\\a.bin"));
        r.start(2, PathBuf::from("C:\\d\\a (2).bin"));
        r
    }

    #[test]
    fn one_unexplained_failure_does_not_swap_the_two() {
        let mut r = two();
        assert_eq!(r.finish(None, false), [], "which one failed is not known yet");
        assert_eq!(r.finish(Some(Path::new("c:\\D\\A.bin")), true), [(1, true), (2, false)]);
    }

    #[test]
    fn success_first_then_failure_without_a_file() {
        let mut r = two();
        assert_eq!(r.finish(Some(Path::new("C:\\d\\a (2).bin")), true), [(2, true)]);
        assert_eq!(r.finish(None, false), [(1, false)]);
    }

    #[test]
    fn two_unexplained_failures_end_both_and_a_single_one_needs_no_file() {
        let mut r = two();
        assert_eq!(r.finish(None, false), []);
        assert_eq!(r.finish(None, false), [(1, false), (2, false)]);
        assert_eq!(r.finish(None, false), [], "nothing left");
        r.start(3, PathBuf::from("x"));
        assert_eq!(r.finish(None, false), [(3, false)]);
    }

    #[test]
    fn an_unmatched_success_is_not_assigned_by_guessing() {
        let mut r = two();
        assert_eq!(r.finish(Some(Path::new("C:\\lain.bin")), true), []);
    }
}
