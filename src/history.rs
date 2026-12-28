//! Undo and redo by snapshot. Projects are a few kilobytes, so whole copies are cheap and exact.

use crate::model::Project;

const LIMIT: usize = 100;

#[derive(Default)]
pub struct History {
    undo: Vec<Project>,
    redo: Vec<Project>,
}

impl History {
    /// Records the state from before a change. Call once per user action, not per drag frame.
    pub fn push(&mut self, before: Project) {
        if self.undo.last() == Some(&before) {
            return;
        }
        if self.undo.len() == LIMIT {
            self.undo.remove(0);
        }
        self.undo.push(before);
        self.redo.clear();
    }

    pub fn undo(&mut self, current: &mut Project) -> bool {
        Self::step(&mut self.undo, &mut self.redo, current)
    }

    pub fn redo(&mut self, current: &mut Project) -> bool {
        Self::step(&mut self.redo, &mut self.undo, current)
    }

    fn step(from: &mut Vec<Project>, to: &mut Vec<Project>, current: &mut Project) -> bool {
        let Some(mut target) = from.pop() else { return false };
        // Ids must never be reused, even after undoing the action that created them.
        target.next_id = target.next_id.max(current.next_id);
        // The canvas follows Settings, not the undo stack.
        target.set_canvas(current.canvas.0, current.canvas.1);
        to.push(std::mem::replace(current, target));
        true
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_restore_state() {
        let mut h = History::default();
        let mut p = Project::default();
        h.push(p.clone());
        p.add_scene("B");
        let after = p.clone();
        assert!(h.undo(&mut p));
        assert_eq!(p.scenes.len(), 1);
        assert_eq!(p.next_id, after.next_id);
        assert!(h.redo(&mut p));
        assert_eq!(p, after);
        assert!(!h.redo(&mut p));
    }

    #[test]
    fn new_change_clears_redo_and_history_is_bounded() {
        let mut h = History::default();
        let mut p = Project::default();
        for i in 0..150 {
            h.push(p.clone());
            p.add_scene(&format!("S{i}"));
        }
        assert_eq!(h.undo.len(), LIMIT);
        h.undo(&mut p);
        h.push(p.clone());
        assert!(!h.can_redo());
    }
}
