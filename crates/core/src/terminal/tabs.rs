//! Open terminals: one tab per server, shared by the whole app.

use crate::servers::Server;

#[derive(Clone, Debug, PartialEq)]
pub struct Tabs {
    pub open: Vec<Server>,
    pub active: Option<String>,
    /// The panel is out of sight; its shells keep running.
    pub hidden: bool,
}

impl Default for Tabs {
    fn default() -> Self {
        Self {
            open: Vec::new(),
            active: None,
            hidden: true,
        }
    }
}

impl Tabs {
    /// A server already open is only brought to the front: one connection each.
    pub fn open(&mut self, server: Server) {
        let id = server.id.clone();
        if !self.open.iter().any(|s| s.id == id) {
            self.open.push(server);
        }
        self.active = Some(id);
        self.hidden = false;
    }

    /// Closing the active tab activates its right neighbour, else the left one;
    /// closing the last one hides the panel.
    pub fn close(&mut self, id: &str) {
        let Some(index) = self.open.iter().position(|s| s.id == id) else {
            return;
        };
        self.open.remove(index);
        if self.active.as_deref() == Some(id) {
            self.active = self
                .open
                .get(index)
                .or_else(|| index.checked_sub(1).and_then(|i| self.open.get(i)))
                .map(|s| s.id.clone());
        }
        if self.open.is_empty() {
            self.hidden = true;
        }
    }

    pub fn activate(&mut self, id: &str) {
        if self.open.iter().any(|s| s.id == id) {
            self.active = Some(id.to_owned());
        }
    }

    pub fn toggle(&mut self) {
        self.hidden = !self.hidden;
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }
}
