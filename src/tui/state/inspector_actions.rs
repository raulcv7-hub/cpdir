//! Right-column panel navigation, toggling, pruned mounting, and jump-to-tree transitions.

use crate::domain::{
    DirectoryTree, InspectorEntry, InspectorEntryKind, InspectorTab, MergeSubtreeOutcome, NodeId,
};
use crate::tui::state::app_state::TuiAppState;
use crate::tui::state::modes::{ActiveModal, PendingLazyDir, WorkspacePane};

impl TuiAppState {
    /// Focuses the right-column panel mapped to `tab`, dismissing any open modal overlay.
    pub fn open_inspector_tab(&mut self, tab: InspectorTab) {
        self.modal = ActiveModal::None;
        self.focus.set_focused_and_refresh(
            WorkspacePane::from_inspector_tab(tab),
            &self.tree,
            &self.metrics,
        );
    }

    /// Cycles focus across all five workspace panes (`Tree <-> Excluded <-> Discarded <-> Secrets <-> Git`).
    pub fn cycle_inspector_tab(&mut self, forward: bool) {
        self.modal = ActiveModal::None;
        let next = if forward {
            self.focus.focused().next()
        } else {
            self.focus.focused().prev()
        };
        self.focus
            .set_focused_and_refresh(next, &self.tree, &self.metrics);
    }

    /// Sets the highlighted entry index inside the active list panel.
    pub fn set_inspector_cursor(&mut self, cursor: usize) {
        if let Some(ins) = self.focus.active_panel_mut() {
            ins.set_cursor(cursor);
        }
    }

    /// Moves the active panel cursor (or scrolls `[5] Git`) by signed `delta` rows.
    pub fn scroll_inspector(&mut self, delta: isize) {
        if self.focus.focused() == WorkspacePane::Git {
            self.focus.scroll_git(delta);
        } else if let Some(ins) = self.focus.active_panel_mut() {
            ins.move_cursor(delta);
        }
    }

    /// Jumps the active panel cursor or Git view to its first row.
    pub const fn inspector_home(&mut self) {
        if matches!(self.focus.focused(), WorkspacePane::Git) {
            self.focus.git_home();
        } else if let Some(ins) = self.focus.active_panel_mut() {
            ins.move_home();
        }
    }

    /// Jumps the active panel cursor or Git view to its last row.
    pub fn inspector_end(&mut self) {
        if self.focus.focused() == WorkspacePane::Git {
            self.focus.git_end();
        } else if let Some(ins) = self.focus.active_panel_mut() {
            ins.move_end();
        }
    }

    /// Toggles selection in `Excluded`/`Secrets`, mounts/unmounts pruned dirs, or cycles Git mode.
    pub fn toggle_inspector_selection(&mut self) {
        enum Action {
            ToggleNode(NodeId),
            LoadLazy(PendingLazyDir),
            LoadOrRemountPruned(String),
            UnmountPruned(String),
            RejectNonText,
        }

        if self.focus.focused() == WorkspacePane::Git {
            self.cycle_git_history_mode();
            return;
        }
        let Some(entry) = self
            .focus
            .active_panel()
            .and_then(|ins| ins.selected_entry())
        else {
            return;
        };
        let action = match &entry.kind {
            InspectorEntryKind::UnreadDir { node_id, .. }
            | InspectorEntryKind::UnreadFile { node_id, .. }
            | InspectorEntryKind::SecretItem { node_id, .. } => Action::ToggleNode(*node_id),
            InspectorEntryKind::LazyIgnoredDir { node_id, .. } => {
                Action::LoadLazy(PendingLazyDir {
                    node_id: *node_id,
                    rel_path: entry.rel_path.clone(),
                    select_after_load: true,
                })
            }
            InspectorEntryKind::DiscardedPrunedDir { mounted_node, .. } => {
                if mounted_node.is_some() {
                    Action::UnmountPruned(entry.rel_path.clone())
                } else {
                    Action::LoadOrRemountPruned(entry.rel_path.clone())
                }
            }
            InspectorEntryKind::DiscardedFile { .. } => Action::RejectNonText,
        };

        match action {
            Action::ToggleNode(node_id) => {
                self.push_undo_snapshot();
                self.tree.toggle_selection(node_id);
                // Keep toggled rows visible in Excluded so users can undo or reveal them immediately.
                if self.focus.focused() == WorkspacePane::Excluded {
                    self.refresh_metrics_keep_active_panel();
                } else {
                    self.refresh_metrics();
                }
            }
            Action::LoadLazy(req) => {
                self.pending_lazy_dir = Some(req);
            }
            Action::LoadOrRemountPruned(rel_path) => {
                if self.tree.remount_pruned_dir(&rel_path).is_some() {
                    self.refresh_metrics();
                    self.nav.refresh(&self.tree);
                    self.focus.refresh_panel_with_note(
                        InspectorTab::Discarded,
                        &self.tree,
                        &self.metrics,
                        format!("Loaded {rel_path}/ (collapsed & unselected)"),
                    );
                } else {
                    self.pending_reingest = Some(rel_path);
                }
            }
            Action::UnmountPruned(rel_path) => {
                if self.tree.unmount_pruned_dir(&rel_path) {
                    self.refresh_metrics();
                    self.nav.refresh(&self.tree);
                    self.focus.refresh_panel_with_note(
                        InspectorTab::Discarded,
                        &self.tree,
                        &self.metrics,
                        format!("Removed {rel_path}/ from tree"),
                    );
                }
            }
            Action::RejectNonText => {
                self.set_inspector_status("Binary or invalid UTF-8 files cannot enter strict XML.");
            }
        }
    }

    /// Expands ancestors, moves the tree cursor to the selected entry, and focuses `[1] Tree`.
    pub fn jump_to_inspector_entry(&mut self) {
        if self.focus.focused() == WorkspacePane::Git {
            self.cycle_git_history_mode();
            return;
        }
        let Some(node_id) = self
            .focus
            .active_panel()
            .and_then(|ins| ins.selected_entry())
            .and_then(InspectorEntry::node_id)
        else {
            return;
        };
        self.tree.expand_ancestors(node_id);
        self.nav.refresh(&self.tree);
        self.nav.jump_to_node(node_id);
        self.modal = ActiveModal::None;
        self.focus
            .set_focused_and_refresh(WorkspacePane::Tree, &self.tree, &self.metrics);
    }

    /// Returns and clears any pending pruned-directory re-scan request triggered from `Discarded`.
    pub fn take_pending_reingest(&mut self) -> Option<String> {
        self.pending_reingest.take()
    }

    /// Sets an informational status message inside the currently focused list panel.
    pub fn set_inspector_status(&mut self, note: impl Into<String>) {
        if let Some(ins) = self.focus.active_panel_mut() {
            ins.set_status_note(note);
        }
    }

    /// Merges a re-scanned pruned directory into the tree as collapsed and unselected by default.
    pub fn apply_reingested_dir(
        &mut self,
        rel_path: &str,
        subtree: DirectoryTree,
        truncated: bool,
    ) -> Option<MergeSubtreeOutcome> {
        let outcome = self.tree.merge_pruned_subtree(rel_path, subtree)?;
        self.refresh_metrics();
        self.nav.refresh(&self.tree);

        let note = if truncated {
            format!("Loaded {rel_path}/ (collapsed, unselected; truncated at entry cap)")
        } else {
            format!("Loaded {rel_path}/ (collapsed & unselected)")
        };
        self.focus.refresh_panel_with_note(
            InspectorTab::Discarded,
            &self.tree,
            &self.metrics,
            note,
        );
        Some(outcome)
    }

    /// Populates an existing lazy-ignored directory node and optionally selects or expands it.
    pub fn apply_lazy_dir_children(
        &mut self,
        dir_id: NodeId,
        rel_path: &str,
        subtree: DirectoryTree,
        truncated: bool,
        select_after_load: bool,
    ) -> Option<MergeSubtreeOutcome> {
        let outcome = self.tree.populate_lazy_dir(dir_id, subtree)?;
        if select_after_load {
            self.push_undo_snapshot();
            self.tree.toggle_selection(dir_id);
        } else {
            self.tree.toggle_expand(dir_id);
        }
        self.refresh_metrics();
        self.nav.refresh(&self.tree);

        if let Some(tab) = self.focus.focused().to_inspector_tab()
            && tab != InspectorTab::Git
        {
            let note = if truncated {
                format!("Loaded {rel_path}/ (truncated at entry cap)")
            } else {
                format!("Loaded {rel_path}/")
            };
            self.focus
                .refresh_panel_with_note(tab, &self.tree, &self.metrics, note);
        }
        Some(outcome)
    }
}
