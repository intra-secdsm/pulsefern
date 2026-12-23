//! The open project with undo history and unsaved-changes tracking.
use pf_model::*;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const HISTORY: usize = 200;
/// Wheel and key nudges closer together than this count as one change.
const COALESCE: Duration = Duration::from_millis(600);

struct Step {
    label: String,
    project: Project,
    rev: u64,
}

pub struct Doc {
    project: Project,
    undo: Vec<Step>,
    redo: Vec<Step>,
    rev: u64,
    saved: u64,
    counter: u64,
    gesture: Option<(u64, Instant)>,
    /// Shown and played instead of `project` until kept or discarded.
    audition: Option<(String, Project)>,
    pub path: Option<PathBuf>,
}

impl Doc {
    pub fn new(project: Project) -> Self {
        Self {
            project,
            undo: vec![],
            redo: vec![],
            rev: 0,
            saved: 0,
            counter: 0,
            gesture: None,
            audition: None,
            path: None,
        }
    }
    pub fn project(&self) -> &Project {
        self.audition.as_ref().map_or(&self.project, |a| &a.1)
    }
    /// The project without anything that is only being auditioned.
    pub fn committed(&self) -> &Project {
        &self.project
    }
    /// Try out a changed project. The next edit keeps it, undo discards it.
    pub fn audition(&mut self, label: &str, p: Project) {
        self.audition = Some((label.into(), p));
    }
    pub fn auditioning(&self) -> Option<&str> {
        self.audition.as_ref().map(|a| a.0.as_str())
    }
    pub fn keep(&mut self) {
        if let Some((label, p)) = self.audition.take() {
            self.edit(&label, |x| *x = p);
        }
    }
    pub fn discard(&mut self) {
        self.audition = None;
    }
    /// Changes whenever the project does.
    pub fn rev(&self) -> u64 {
        self.rev
    }
    pub fn dirty(&self) -> bool {
        self.rev != self.saved
    }
    pub fn mark_saved(&mut self) {
        self.saved = self.rev;
    }
    /// Recovered work has no saved counterpart.
    pub fn mark_unsaved(&mut self) {
        self.saved = u64::MAX;
    }

    fn checkpoint(&mut self, label: &str) {
        self.undo.push(Step { label: label.into(), project: self.project.clone(), rev: self.rev });
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }
    fn bump(&mut self) {
        self.counter += 1;
        self.rev = self.counter;
    }

    /// Make one undoable change. Nothing is recorded if `f` changes nothing.
    pub fn edit<T>(&mut self, label: &str, f: impl FnOnce(&mut Project) -> T) -> T {
        self.keep();
        self.gesture = None;
        let before = self.project.clone();
        let r = f(&mut self.project);
        if self.project != before {
            let after = std::mem::replace(&mut self.project, before);
            self.checkpoint(label);
            self.project = after;
            self.bump();
        }
        r
    }

    /// Continuous change, such as a knob drag. All calls with the same `key`
    /// until [`Self::settle`] ends the gesture share one undo step.
    pub fn drag(&mut self, key: u64, label: &str, f: impl FnOnce(&mut Project)) {
        self.keep();
        if self.gesture.is_none_or(|g| g.0 != key) {
            self.checkpoint(label);
        }
        self.gesture = Some((key, Instant::now()));
        f(&mut self.project);
        self.bump();
    }
    /// Call once per frame; `held` is whether a pointer button is down.
    pub fn settle(&mut self, held: bool) {
        if !held && self.gesture.is_some_and(|g| g.1.elapsed() > COALESCE) {
            self.gesture = None;
        }
    }
    /// End the running gesture at once, for example on pointer release.
    pub fn end_gesture(&mut self) {
        self.gesture = None;
    }

    pub fn undo_label(&self) -> Option<&str> {
        if self.audition.is_some() {
            return Some("Audition");
        }
        self.undo.last().map(|s| s.label.as_str())
    }
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|s| s.label.as_str())
    }
    pub fn undo(&mut self) -> bool {
        if self.audition.take().is_some() {
            return true;
        }
        Self::travel(&mut self.undo, &mut self.redo, &mut self.project, &mut self.rev, &mut self.gesture)
    }
    pub fn redo(&mut self) -> bool {
        self.discard();
        Self::travel(&mut self.redo, &mut self.undo, &mut self.project, &mut self.rev, &mut self.gesture)
    }
    fn travel(
        from: &mut Vec<Step>,
        to: &mut Vec<Step>,
        now: &mut Project,
        rev: &mut u64,
        gesture: &mut Option<(u64, Instant)>,
    ) -> bool {
        let Some(s) = from.pop() else { return false };
        *gesture = None;
        let old = std::mem::replace(now, s.project);
        to.push(Step { label: s.label, project: old, rev: *rev });
        *rev = s.rev;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_and_dirty_state() {
        let mut d = Doc::new(Project::empty());
        d.edit("a", |p| p.name = "a".into());
        d.mark_saved();
        d.edit("b", |p| p.name = "b".into());
        assert!(d.dirty());
        assert_eq!(d.undo_label(), Some("b"));
        assert!(d.undo());
        assert!(!d.dirty() && d.project().name == "a");
        assert!(d.redo() && d.dirty() && d.project().name == "b");
        assert!(d.undo() && d.undo() && !d.undo());
        assert!(d.dirty());
        // A new edit must not collide with a revision that was undone.
        d.edit("c", |p| p.name = "c".into());
        assert!(d.dirty() && d.redo_label().is_none());
    }

    #[test]
    fn drags_coalesce_and_empty_edits_vanish() {
        let mut d = Doc::new(Project::empty());
        d.edit("nothing", |_| ());
        assert!(d.undo_label().is_none() && !d.dirty());
        for i in 1..50 {
            d.drag(7, "volume", |p| p.master.strip[0] = -(i as f32) * 0.1);
        }
        d.end_gesture();
        d.drag(7, "volume", |p| p.master.strip[0] = -20.0);
        assert!(d.undo() && (d.project().master.strip[0] + 4.9).abs() < 1e-4);
        assert!(d.undo() && d.project().master.strip[0] == 0.0 && !d.undo());
    }
}
