//! The tabs the user visited: `Alt+Left` goes back and `Alt+Right` forward.

use super::*;

/// Visits kept; older ones drop out of the list.
const MAX_VISITED: usize = 50;

impl App {
    /// Makes tab `i` active and records the visit, unless it is the current
    /// one. A visit after going back drops the tabs ahead.
    pub(super) fn set_active(&mut self, i: usize) {
        self.active = i;
        let Some(id) = self.tabs.get(i).map(|t| t.id) else {
            return;
        };
        if self.visited.get(self.visited_at) == Some(&id) {
            return;
        }
        self.visited.truncate(self.visited_at + 1);
        self.visited.push(id);
        if self.visited.len() > MAX_VISITED {
            self.visited.remove(0);
        }
        self.visited_at = self.visited.len() - 1;
        self.session_dirty = true;
    }

    /// Goes to the tab visited before the active one.
    pub(super) fn tab_back(&mut self) {
        self.tab_step(-1);
    }

    /// Goes to the tab visited after the active one, once you came back.
    pub(super) fn tab_forward(&mut self) {
        self.tab_step(1);
    }

    fn tab_step(&mut self, dir: isize) {
        // Tabs that closed since leave the list first.
        let cur = self.visited.get(self.visited_at).copied();
        self.visited
            .retain(|id| self.tabs.iter().any(|t| t.id == *id));
        self.visited_at = cur
            .and_then(|c| self.visited.iter().position(|v| *v == c))
            .unwrap_or(0);
        let next = if dir < 0 {
            self.visited_at.checked_sub(1)
        } else {
            Some(self.visited_at + 1).filter(|n| *n < self.visited.len())
        };
        let Some(next) = next else {
            return;
        };
        self.visited_at = next;
        if let Some(i) = self.tabs.iter().position(|t| t.id == self.visited[next]) {
            self.active = i;
            self.complete = None;
            self.session_dirty = true;
        }
    }
}
