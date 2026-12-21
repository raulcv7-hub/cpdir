//! Arena-preserving mount, unmount, remount, and lazy population of directory subtrees.

use std::cmp::Ordering;

use crate::domain::selection::PrunedDirReason;
use crate::domain::tree::{
    DirLoadState, DirectoryTree, NodeId, NodeKind, PrunedDir, PrunedMountState, TreeNode,
};

/// Result emitted after merging a re-ingested pruned subtree into [`DirectoryTree`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeSubtreeOutcome {
    /// Handle assigned to the newly inserted or populated directory node.
    pub inserted_dir: NodeId,
    /// Mapping from `(subtree_node_id, target_tree_node_id)` for remapping content buffers.
    pub id_map: Vec<(NodeId, NodeId)>,
}

impl DirectoryTree {
    /// Mounts a scanned pruned `subtree` at `pruned_rel_path` collapsed and unselected by default.
    ///
    /// Keeps the pruned directory as a single toggleable entry in `pruned_dirs` and suppresses
    /// nested pruned entries so `[3] Discarded` never expands into internal artifacts.
    pub fn merge_pruned_subtree(
        &mut self,
        pruned_rel_path: &str,
        subtree: Self,
    ) -> Option<MergeSubtreeOutcome> {
        if subtree.nodes.is_empty() {
            return None;
        }
        let (parent_id, dir_name) = self.resolve_parent_and_name(pruned_rel_path)?;
        let base_idx = self.nodes.len();
        let inserted_dir = NodeId(base_idx);
        let mut id_map = Vec::with_capacity(subtree.nodes.len());

        for (offset, mut node) in subtree.nodes.into_iter().enumerate() {
            let old_id = NodeId(offset);
            let new_id = NodeId(base_idx + offset);
            id_map.push((old_id, new_id));

            remap_subtree_node(
                &mut node,
                offset,
                base_idx,
                parent_id,
                dir_name,
                pruned_rel_path,
            );
            self.nodes.push(node);
        }

        for (old_id, findings) in subtree.secret_findings {
            self.secret_findings
                .insert(NodeId(base_idx + old_id.index()), findings);
        }

        if let Some(entry) = self
            .pruned_dirs
            .iter_mut()
            .find(|e| e.rel_path == pruned_rel_path)
        {
            entry.mount_state = PrunedMountState::Mounted(inserted_dir);
        } else {
            self.pruned_dirs.push(PrunedDir {
                rel_path: pruned_rel_path.to_owned(),
                reason: PrunedDirReason::DependencyOrVcs,
                mount_state: PrunedMountState::Mounted(inserted_dir),
            });
        }

        self.insert_dir_sorted(parent_id, inserted_dir, dir_name);
        Some(MergeSubtreeOutcome {
            inserted_dir,
            id_map,
        })
    }

    /// Detaches a mounted pruned directory from `[1] Tree` and clears selections inside it.
    pub fn unmount_pruned_dir(&mut self, pruned_rel_path: &str) -> bool {
        let Some(pos) = self
            .pruned_dirs
            .iter()
            .position(|p| p.rel_path == pruned_rel_path)
        else {
            return false;
        };
        let PrunedMountState::Mounted(dir_id) = self.pruned_dirs[pos].mount_state else {
            return false;
        };
        if let Some(parent_id) = self.nodes.get(dir_id.index()).and_then(|n| n.parent)
            && let Some(NodeKind::Directory(parent_dir)) =
                self.nodes.get_mut(parent_id.index()).map(|n| &mut n.kind)
        {
            parent_dir.children.retain(|&cid| cid != dir_id);
        }
        self.reset_detached_subtree(dir_id);
        self.pruned_dirs[pos].mount_state = PrunedMountState::Detached(dir_id);
        true
    }

    /// Re-attaches a previously scanned pruned directory collapsed and unselected in `O(1)`.
    pub fn remount_pruned_dir(&mut self, pruned_rel_path: &str) -> Option<NodeId> {
        let pos = self
            .pruned_dirs
            .iter()
            .position(|p| p.rel_path == pruned_rel_path)?;
        let PrunedMountState::Detached(dir_id) = self.pruned_dirs[pos].mount_state else {
            return None;
        };
        let (parent_id, dir_name) = {
            let node = self.nodes.get(dir_id.index())?;
            (node.parent?, node.name.clone())
        };
        self.insert_dir_sorted(parent_id, dir_id, &dir_name);
        self.pruned_dirs[pos].mount_state = PrunedMountState::Mounted(dir_id);
        Some(dir_id)
    }

    /// Populates an existing [`DirLoadState::LazyIgnored`] directory node with scanned children
    /// while preserving existing [`NodeId`] handles and parent-before-child arena ordering.
    pub fn populate_lazy_dir(
        &mut self,
        dir_id: NodeId,
        subtree: Self,
    ) -> Option<MergeSubtreeOutcome> {
        let mut nodes_iter = subtree.nodes.into_iter();
        let root_node = nodes_iter.next()?;
        let NodeKind::Directory(sub_root) = root_node.kind else {
            return None;
        };
        let parent_rel = match self.nodes.get(dir_id.0) {
            Some(n) if matches!(n.kind, NodeKind::Directory(_)) => n.rel_path.clone(),
            _ => return None,
        };

        let base_idx = self.nodes.len();
        let mut id_map = Vec::with_capacity(nodes_iter.len());

        for (idx_minus_one, mut node) in nodes_iter.enumerate() {
            let old_id = NodeId(idx_minus_one + 1);
            let new_id = NodeId(base_idx + idx_minus_one);
            id_map.push((old_id, new_id));

            node.parent = match node.parent {
                Some(NodeId(0)) | None => Some(dir_id),
                Some(pid) => Some(NodeId(base_idx + pid.index() - 1)),
            };
            node.rel_path = if parent_rel.is_empty() {
                node.rel_path
            } else {
                format!("{parent_rel}/{}", node.rel_path)
            };
            if let NodeKind::Directory(dir) = &mut node.kind {
                dir.is_expanded = false;
                dir.folder_override = None;
                for cid in &mut dir.children {
                    *cid = NodeId(base_idx + cid.index() - 1);
                }
            }
            self.nodes.push(node);
        }

        for (old_id, findings) in subtree.secret_findings {
            if let Some(adj) = old_id.index().checked_sub(1) {
                self.secret_findings
                    .insert(NodeId(base_idx + adj), findings);
            }
        }
        append_nested_pruned(&mut self.pruned_dirs, subtree.pruned_dirs, &parent_rel);

        if let Some(NodeKind::Directory(dir)) = self.nodes.get_mut(dir_id.0).map(|n| &mut n.kind) {
            dir.children = sub_root
                .children
                .into_iter()
                .filter_map(|cid| cid.index().checked_sub(1).map(|adj| NodeId(base_idx + adj)))
                .collect();
            dir.load_state = DirLoadState::Loaded;
        }

        Some(MergeSubtreeOutcome {
            inserted_dir: dir_id,
            id_map,
        })
    }

    fn reset_detached_subtree(&mut self, root_id: NodeId) {
        let mut stack = vec![root_id];
        while let Some(curr) = stack.pop() {
            match &mut self.nodes[curr.index()].kind {
                NodeKind::Directory(dir) => {
                    dir.is_expanded = false;
                    dir.folder_override = None;
                    stack.extend(dir.children.iter().copied());
                }
                NodeKind::TextFile(file) => {
                    file.state.reset_to_natural();
                }
                NodeKind::DiscardedFile(_) => {}
            }
        }
    }

    fn resolve_parent_and_name<'a>(&self, rel_path: &'a str) -> Option<(NodeId, &'a str)> {
        let (parent_rel, dir_name) = match rel_path.rsplit_once('/') {
            Some((p, name)) => (p, name),
            None => ("", rel_path),
        };
        if dir_name.is_empty() {
            return None;
        }
        if parent_rel.is_empty() {
            return Some((Self::ROOT, dir_name));
        }
        let idx = self
            .nodes
            .iter()
            .position(|n| n.rel_path == parent_rel && matches!(n.kind, NodeKind::Directory(_)))?;
        Some((NodeId(idx), dir_name))
    }

    fn insert_dir_sorted(&mut self, parent_id: NodeId, new_dir_id: NodeId, new_name: &str) {
        let lower_new = new_name.to_ascii_lowercase();
        let insert_pos = {
            let NodeKind::Directory(parent_dir) = &self.nodes[parent_id.0].kind else {
                return;
            };
            parent_dir
                .children
                .iter()
                .position(|&cid| {
                    let child = &self.nodes[cid.0];
                    if !matches!(child.kind, NodeKind::Directory(_)) {
                        return true;
                    }
                    let child_lower = child.name.to_ascii_lowercase();
                    match lower_new.cmp(&child_lower) {
                        Ordering::Less => true,
                        Ordering::Equal => new_name < child.name.as_str(),
                        Ordering::Greater => false,
                    }
                })
                .unwrap_or(parent_dir.children.len())
        };

        if let NodeKind::Directory(parent_dir) = &mut self.nodes[parent_id.0].kind {
            parent_dir.children.insert(insert_pos, new_dir_id);
        }
    }
}

fn append_nested_pruned(dst: &mut Vec<PrunedDir>, nested: Vec<PrunedDir>, prefix: &str) {
    for item in nested {
        let full = if item.rel_path.is_empty() {
            prefix.to_owned()
        } else if prefix.is_empty() {
            item.rel_path
        } else {
            format!("{prefix}/{}", item.rel_path)
        };
        dst.push(PrunedDir {
            rel_path: full,
            reason: item.reason,
            mount_state: PrunedMountState::Unmounted,
        });
    }
}

fn remap_subtree_node(
    node: &mut TreeNode,
    offset: usize,
    base_idx: usize,
    parent_id: NodeId,
    dir_name: &str,
    pruned_rel_path: &str,
) {
    if offset == 0 {
        node.parent = Some(parent_id);
        dir_name.clone_into(&mut node.name);
        pruned_rel_path.clone_into(&mut node.rel_path);
    } else {
        node.parent = node.parent.map(|pid| NodeId(base_idx + pid.index()));
        node.rel_path = format!("{pruned_rel_path}/{}", node.rel_path);
    }

    match &mut node.kind {
        NodeKind::Directory(dir) => {
            dir.is_expanded = false;
            dir.folder_override = None;
            for cid in &mut dir.children {
                *cid = NodeId(base_idx + cid.index());
            }
        }
        NodeKind::TextFile(file) => file.state.mark_pruned(),
        NodeKind::DiscardedFile(_) => {}
    }
}
