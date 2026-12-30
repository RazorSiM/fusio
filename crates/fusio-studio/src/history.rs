//! Undo, and changes that go on while a pointer moves.

use std::collections::VecDeque;

use crate::draft::ProjectDraft;
use crate::edit::{Edit, EditError};

/// How many steps can be taken back.
const STEPS: usize = 200;

/// A step that can be taken back or made again.
#[derive(Debug, Clone)]
struct Step {
    /// What was done, for people.
    label: String,
    /// The other side of it: before it for one to take back, after it for one to make again.
    draft: ProjectDraft,
}

/// A draft with its past.
#[derive(Debug, Clone)]
pub struct History {
    now: ProjectDraft,
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    /// A change that is still going on, such as a drag, and how it all was before.
    live: Option<ProjectDraft>,
}

impl History {
    #[must_use]
    pub fn new(draft: ProjectDraft) -> Self {
        Self {
            now: draft,
            undo: VecDeque::new(),
            redo: Vec::new(),
            live: None,
        }
    }

    #[must_use]
    pub fn now(&self) -> &ProjectDraft {
        &self.now
    }

    /// Make a change, as one step. One that changes nothing is no step.
    pub fn edit(&mut self, edit: &Edit) -> Result<(), EditError> {
        self.stop();
        let mut draft = self.now.clone();
        edit.apply(&mut draft)?;
        self.step(edit.label(), draft);
        Ok(())
    }

    /// Show a change that is not decided yet. It counts from how it all was when it began, so that
    /// each one replaces the one before: where a pointer went on its way does not matter.
    pub fn edit_live(&mut self, edit: &Edit) -> Result<(), EditError> {
        let mut draft = self.before().clone();
        edit.apply(&mut draft)?;
        let before = std::mem::replace(&mut self.now, draft);
        self.live.get_or_insert(before);
        Ok(())
    }

    /// How it all is without the change that is going on.
    #[must_use]
    pub fn before(&self) -> &ProjectDraft {
        self.live.as_ref().unwrap_or(&self.now)
    }

    /// Whether a change is going on.
    #[must_use]
    pub fn is_live(&self) -> bool {
        self.live.is_some()
    }

    /// Keep the change that is going on, as one step.
    pub fn keep(&mut self, label: impl Into<String>) {
        if let Some(before) = self.live.take() {
            let after = std::mem::replace(&mut self.now, before);
            self.step(label.into(), after);
        }
    }

    /// Forget the change that is going on.
    pub fn stop(&mut self) {
        if let Some(before) = self.live.take() {
            self.now = before;
        }
    }

    /// Go on with another draft, as one step: files that changed on disk.
    pub fn replace(&mut self, label: impl Into<String>, draft: ProjectDraft) {
        self.stop();
        self.step(label.into(), draft);
    }

    /// Go on with another draft without a step, because nobody can want the one before.
    pub fn restart(&mut self, draft: ProjectDraft) {
        *self = Self::new(draft);
    }

    fn step(&mut self, label: String, draft: ProjectDraft) {
        if draft == self.now {
            return;
        }
        let draft = std::mem::replace(&mut self.now, draft);
        self.undo.push_back(Step { label, draft });
        if self.undo.len() > STEPS {
            self.undo.pop_front();
        }
        self.redo.clear();
    }

    /// What the next step back takes back.
    #[must_use]
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.back().map(|step| &*step.label)
    }

    /// What the next step forward makes again.
    #[must_use]
    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|step| &*step.label)
    }

    /// Take back the change that is going on, or else the last step. Whether there was one.
    pub fn undo(&mut self) -> bool {
        if self.live.is_some() {
            self.stop();
            return true;
        }
        let Some(Step { label, draft }) = self.undo.pop_back() else {
            return false;
        };
        let draft = std::mem::replace(&mut self.now, draft);
        self.redo.push(Step { label, draft });
        true
    }

    /// Make the step again that was taken back last. Whether there was one.
    pub fn redo(&mut self) -> bool {
        if self.live.is_some() {
            return false;
        }
        let Some(Step { label, draft }) = self.redo.pop() else {
            return false;
        };
        let draft = std::mem::replace(&mut self.now, draft);
        self.undo.push_back(Step { label, draft });
        true
    }
}
