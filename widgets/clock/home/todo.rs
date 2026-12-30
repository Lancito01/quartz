//! The to-do list: one list in the order its owner gave it, of which those that are ticked show apart.

use super::State;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Todo {
    pub id: u64,
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

/// Letters in one, and how many there can be.
pub const LONGEST: usize = 500;
pub const MOST: usize = 2000;

/// What was deleted, with where it was.
pub type Deleted = Vec<(usize, Todo)>;

impl State {
    /// Puts one at the top. False if there's nothing to add, or no room.
    pub fn add(&mut self, text: &str, now: i64) -> bool {
        let text: String = text.trim().chars().take(LONGEST).collect();
        if text.is_empty() || self.todos.len() >= MOST {
            return false;
        }
        let id = self.fresh(now);
        self.todos.insert(
            0,
            Todo {
                id,
                text,
                done: false,
            },
        );
        true
    }

    pub fn todo(&self, id: u64) -> Option<&Todo> {
        self.todos.iter().find(|todo| todo.id == id)
    }

    pub fn tick(&mut self, id: u64) {
        if let Some(todo) = self.todos.iter_mut().find(|todo| todo.id == id) {
            todo.done = !todo.done;
        }
    }

    /// Gives it another text. Without one it's deleted.
    pub fn write(&mut self, id: u64, text: &str) -> Deleted {
        let text: String = text.trim().chars().take(LONGEST).collect();
        if text.is_empty() {
            return self.delete(id);
        }
        if let Some(todo) = self.todos.iter_mut().find(|todo| todo.id == id) {
            todo.text = text;
        }
        Vec::new()
    }

    pub fn delete(&mut self, id: u64) -> Deleted {
        self.take(|todo| todo.id == id)
    }

    pub fn delete_done(&mut self) -> Deleted {
        self.take(|todo| todo.done)
    }

    fn take(&mut self, which: impl Fn(&Todo) -> bool) -> Deleted {
        let all = std::mem::take(&mut self.todos);
        let mut gone = Vec::new();
        for (at, todo) in all.into_iter().enumerate() {
            match which(&todo) {
                true => gone.push((at, todo)),
                false => self.todos.push(todo),
            }
        }
        gone
    }

    /// Puts back what was deleted, as near to where it was as there is.
    pub fn put_back(&mut self, deleted: Deleted) {
        for (at, todo) in deleted {
            if self.todo(todo.id).is_none() {
                self.todos.insert(at.min(self.todos.len()), todo);
            }
        }
    }

    pub fn open(&self) -> impl DoubleEndedIterator<Item = &Todo> {
        self.todos.iter().filter(|todo| !todo.done)
    }

    pub fn done(&self) -> impl DoubleEndedIterator<Item = &Todo> {
        self.todos.iter().filter(|todo| todo.done)
    }

    /// Makes it the one at `to` of the open ones, or of the ticked ones if it's ticked. True if that's another place.
    pub fn arrange(&mut self, id: u64, to: usize) -> bool {
        let Some(from) = self.todos.iter().position(|todo| todo.id == id) else {
            return false;
        };
        let todo = self.todos.remove(from);
        let alike = self
            .todos
            .iter()
            .enumerate()
            .filter(|(_, other)| other.done == todo.done);
        let places: Vec<usize> = alike.map(|(at, _)| at).collect();
        let new = match (places.get(to), places.last()) {
            (Some(at), _) => *at,
            (None, Some(last)) => last + 1,
            (None, None) => from,
        };
        // Next to the same ones it's where it was, whatever is between them.
        let was = places.iter().filter(|at| **at < from).count();
        let same = was == to.min(places.len());
        self.todos.insert(if same { from } else { new }, todo);
        !same
    }

    /// One up or down among its like.
    pub fn nudge(&mut self, id: u64, down: bool) -> bool {
        let Some(todo) = self.todo(id) else {
            return false;
        };
        let alike = self.todos.iter().filter(|other| other.done == todo.done);
        let at = alike.take_while(|other| other.id != id).count();
        match (down, at) {
            (false, 0) => false,
            (false, _) => self.arrange(id, at - 1),
            (true, _) => self.arrange(id, at + 1),
        }
    }
}

