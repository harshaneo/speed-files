//! What was done, so that it can be undone, and what was undone, so that it can be done again.

use crate::{Done, Job, Path, Step, is_in};

/// So many things can be undone.
const MOST: usize = 50;

#[derive(Default)]
pub struct History {
    /// The last one at the end, like in `undone`.
    done: Vec<Vec<Step>>,
    undone: Vec<Vec<Step>>,
}

impl History {
    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// The job that undoes the last thing. What came of it has to be given to `keep`.
    pub fn undo(&mut self) -> Option<Job> {
        self.done.pop().map(|steps| Job::Undo { steps })
    }

    /// The job that does again what was undone last. What came of it has to be given to `keep`.
    pub fn redo(&mut self) -> Option<Job> {
        self.undone.pop().map(|steps| Job::Redo { steps })
    }

    /// To be told after every job.
    pub fn keep(&mut self, job: &Job, done: &Done) {
        let (from, to) = match job {
            Job::Undo { .. } => (&mut self.done, &mut self.undone),
            Job::Redo { .. } => (&mut self.undone, &mut self.done),
            _ => {
                // Something new was done, so what was undone before belongs to a past that is no more.
                if !done.steps.is_empty() || done.count > 0 {
                    self.undone.clear();
                }
                (&mut self.undone, &mut self.done)
            }
        };
        // If a name was taken, the thing is called differently now. What is still to come has to mean that one,
        // and not whatever took its name.
        for (wanted, got) in &done.elsewhere {
            from.iter_mut().flatten().for_each(|step| step.follow(wanted, got));
        }
        if !done.left.is_empty() {
            from.push(done.left.clone());
        }
        if !done.steps.is_empty() {
            to.push(done.steps.clone());
        }
        if self.done.len() > MOST {
            self.done.remove(0);
        }
    }
}

impl Step {
    /// `wanted` is at `got` now, with everything in it.
    fn follow(&mut self, wanted: &[u16], got: &[u16]) {
        let follow = |path: &mut Path| {
            if is_in(path, wanted) {
                *path = [got, &path[wanted.len()..]].concat();
            }
        };
        match self {
            Step::Moved { from, to } => [from, to].into_iter().for_each(follow),
            Step::Copied { to: at } | Step::Binned { from: at, .. } | Step::Made { at } | Step::Removed { at } | Step::ReadOnly { at, .. } | Step::Hidden { at, .. } | Step::Turned { at, .. } => follow(at),
        }
    }
}
