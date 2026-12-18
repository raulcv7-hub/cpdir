//! Lightweight selection-override snapshots powering multi-step undo (`Ctrl+Z`).

use crate::domain::node::NodeKind;
use crate::domain::tree::DirectoryTree;

/// Captured override flags for every directory and text file in [`DirectoryTree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionSnapshot {
    entries: Vec<NodeOverride>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NodeOverride {
    Dir(Option<bool>),
    Text(Option<bool>),
    Other,
}

impl DirectoryTree {
    /// Captures current directory and file override flags for later restoration.
    #[must_use]
    pub fn capture_selection(&self) -> SelectionSnapshot {
        let entries = self
            .nodes
            .iter()
            .map(|node| match &node.kind {
                NodeKind::Directory(dir) => NodeOverride::Dir(dir.folder_override),
                NodeKind::TextFile(file) => NodeOverride::Text(file.state.user_override()),
                NodeKind::DiscardedFile(_) => NodeOverride::Other,
            })
            .collect();
        SelectionSnapshot { entries }
    }

    /// Restores override flags from `snapshot` across matching node indices.
    ///
    /// Nodes appended after the snapshot (for example by lazy directory loading) keep their
    /// current defaults.
    pub fn restore_selection(&mut self, snapshot: &SelectionSnapshot) {
        for (node, &saved) in self.nodes.iter_mut().zip(snapshot.entries.iter()) {
            match (&mut node.kind, saved) {
                (NodeKind::Directory(dir), NodeOverride::Dir(ovr)) => {
                    dir.folder_override = ovr;
                }
                (NodeKind::TextFile(file), NodeOverride::Text(ovr)) => match ovr {
                    Some(explicit) => file.state.set_selected(explicit),
                    None => file.state.reset_to_natural(),
                },
                _ => {}
            }
        }
    }
}
