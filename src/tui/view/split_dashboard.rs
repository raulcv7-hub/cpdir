//! Orchestrates wide two-column split dashboard and narrow single-pane tabbed fallback.

use ratatui::Frame;
use ratatui::layout::Rect;

use crate::domain::InspectorTab;
use crate::tui::input::layout::TuiViewportAreas;
use crate::tui::input::split_layout::{
    compute_narrow_areas, compute_split_areas, is_split_viewport,
};
use crate::tui::state::{TuiAppState, WorkspacePane};
use crate::tui::view::git_panel::render_git_box;
use crate::tui::view::inspector_tabs::render_narrow_tab_bar;
use crate::tui::view::panel_box::{PanelBoxSpec, render_panel_box};
use crate::tui::view::summary_box::{render_compact_summary, render_summary_box};
use crate::tui::view::tree_view::render_tree_panel;

pub(super) fn render_workspace_body(
    frame: &mut Frame<'_>,
    full_area: Rect,
    body: Rect,
    state: &TuiAppState,
    layout: &mut TuiViewportAreas,
) {
    let focused = state.focused_pane();
    if is_split_viewport(full_area) {
        layout.is_split = true;
        let split = compute_split_areas(body, focused);
        layout.tree_body = split.tree;
        layout.pane_rects = split.pane_rects();

        render_tree_panel(frame, split.tree, state, focused == WorkspacePane::Tree);
        render_panel_box(
            frame,
            PanelBoxSpec {
                area: split.excluded,
                tab: InspectorTab::Unread,
                is_focused: focused == WorkspacePane::Excluded,
                split_slot: Some(0),
            },
            state,
            layout,
        );
        render_panel_box(
            frame,
            PanelBoxSpec {
                area: split.discarded,
                tab: InspectorTab::Discarded,
                is_focused: focused == WorkspacePane::Discarded,
                split_slot: Some(1),
            },
            state,
            layout,
        );
        render_panel_box(
            frame,
            PanelBoxSpec {
                area: split.secrets,
                tab: InspectorTab::Secrets,
                is_focused: focused == WorkspacePane::Secrets,
                split_slot: Some(2),
            },
            state,
            layout,
        );
        render_git_box(
            frame,
            split.git,
            state,
            focused == WorkspacePane::Git,
            layout,
        );
        render_summary_box(frame, split.summary, state);
        return;
    }

    layout.is_split = false;
    let narrow = compute_narrow_areas(body);
    layout.inspector_tabs = narrow.tabs;
    render_narrow_tab_bar(frame, narrow.tabs, state, layout);

    match focused {
        WorkspacePane::Tree => {
            layout.tree_body = narrow.main;
            render_tree_panel(frame, narrow.main, state, true);
        }
        WorkspacePane::Excluded | WorkspacePane::Discarded | WorkspacePane::Secrets => {
            if let Some(tab) = focused.to_inspector_tab() {
                render_panel_box(
                    frame,
                    PanelBoxSpec {
                        area: narrow.main,
                        tab,
                        is_focused: true,
                        split_slot: None,
                    },
                    state,
                    layout,
                );
            }
        }
        WorkspacePane::Git => {
            render_git_box(frame, narrow.main, state, true, layout);
        }
    }

    if narrow.summary.height > 0 {
        render_compact_summary(frame, narrow.summary, state);
    }
}
