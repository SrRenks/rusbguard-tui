use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::widgets::{Cell, Paragraph, Row, Table, TableState};

use crate::domain::topology::{TopologyNode, VisibleNode};
use crate::ui::app::App;
use crate::ui::text::sanitize;
use crate::ui::views::{device_details, panel, status_text};

const MAX_TREE_DEPTH: usize = 4;
const WIDE_COLUMNS_MIN_WIDTH: u16 = 84;
const TREE_INDENT_WIDTH: u16 = 2;
const TREE_MIN_LABEL_WIDTH: u16 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopologyLayout {
    Tree,
    PathTable,
}

pub fn choose_layout(max_depth: usize, width: u16) -> TopologyLayout {
    let indent = max_depth.saturating_sub(1) as u16 * TREE_INDENT_WIDTH;
    if max_depth <= MAX_TREE_DEPTH && indent + TREE_MIN_LABEL_WIDTH <= width {
        TopologyLayout::Tree
    } else {
        TopologyLayout::PathTable
    }
}

pub fn render(frame: &mut Frame, app: &App, area: Rect) {
    if app.show_inspector() {
        render_details(frame, app, area);
        return;
    }
    if area.width >= 100 {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(area);
        render_list(frame, app, chunks[0]);
        render_details(frame, app, chunks[1]);
    } else {
        render_list(frame, app, area);
    }
}

fn render_list(frame: &mut Frame, app: &App, area: Rect) {
    let nodes = app.topology_visible();
    let total = app.topology().all_nodes().len();
    if nodes.is_empty() {
        let message = if app.state().devices_are_fresh() {
            "No USB topology data. Press r to refresh; ? for help."
        } else {
            "No fresh USB topology data: waiting for D-Bus or permission. Press r to retry."
        };
        frame.render_widget(
            Paragraph::new(message).block(panel(format!(" Topology ({total}) "))),
            area,
        );
        return;
    }
    let layout = choose_layout(app.topology().max_depth(), area.width);
    let layout_label = match layout {
        TopologyLayout::Tree => "tree",
        TopologyLayout::PathTable => "path",
    };
    let title = format!(" Topology ({total} nodes) | {layout_label} | Enter/i details ");
    let rows = nodes
        .iter()
        .map(|entry| row_for(app, entry, layout, area.width))
        .collect::<Vec<_>>();
    let (header, constraints) = columns(layout, area.width);
    let table = Table::new(rows, constraints)
        .header(header.style(Style::default().add_modifier(Modifier::BOLD)))
        .block(panel(title))
        .column_spacing(1)
        .highlight_symbol("▶ ")
        .row_highlight_style(Style::default().fg(Color::Black).bg(Color::Cyan));
    let mut state = TableState::new().with_selected(app.topology_selected_index());
    frame.render_stateful_widget(table, area, &mut state);
}

fn columns(layout: TopologyLayout, width: u16) -> (Row<'static>, Vec<Constraint>) {
    let wide = width >= WIDE_COLUMNS_MIN_WIDTH;
    match (layout, wide) {
        (TopologyLayout::Tree, true) => (
            Row::new(vec!["Device", "Type", "Port", "Status", "VID:PID"]),
            vec![
                Constraint::Min(18),
                Constraint::Length(12),
                Constraint::Length(5),
                Constraint::Length(8),
                Constraint::Length(9),
            ],
        ),
        (TopologyLayout::Tree, false) => (
            Row::new(vec!["Device", "Type", "Port", "Status"]),
            vec![
                Constraint::Min(18),
                Constraint::Length(12),
                Constraint::Length(5),
                Constraint::Length(8),
            ],
        ),
        (TopologyLayout::PathTable, true) => (
            Row::new(vec!["Path", "Device", "Type", "Status", "VID:PID"]),
            vec![
                Constraint::Min(20),
                Constraint::Min(14),
                Constraint::Length(12),
                Constraint::Length(8),
                Constraint::Length(9),
            ],
        ),
        (TopologyLayout::PathTable, false) => (
            Row::new(vec!["Path", "Device", "Type", "Status"]),
            vec![
                Constraint::Min(18),
                Constraint::Min(12),
                Constraint::Length(11),
                Constraint::Length(8),
            ],
        ),
    }
}

fn row_for(app: &App, entry: &VisibleNode<'_>, layout: TopologyLayout, width: u16) -> Row<'static> {
    let node = entry.node;
    let label = sanitize(&node.label, 80);
    let device = match layout {
        TopologyLayout::Tree => {
            let indent = "  ".repeat(entry.depth);
            let marker = fold_marker(entry);
            format!("{indent}{marker}{label}")
        }
        TopologyLayout::PathTable => {
            let marker = if entry.has_children {
                if entry.expanded { "▾ " } else { "▸ " }
            } else {
                ""
            };
            format!("{marker}{label}")
        }
    };
    let node_type = sanitize(node.kind.label(), 24);
    let status = status_text(node.target);
    let vid_pid = node
        .vid_pid
        .as_deref()
        .map(|value| sanitize(value, 12))
        .unwrap_or_else(|| "?".to_owned());
    let wide = width >= WIDE_COLUMNS_MIN_WIDTH;
    match layout {
        TopologyLayout::Tree => {
            let port = node
                .port
                .as_deref()
                .map(|port| format!("p{port}"))
                .unwrap_or_else(|| "-".to_owned());
            let mut cells = vec![
                Cell::from(device),
                Cell::from(node_type),
                Cell::from(port),
                Cell::from(status),
            ];
            if wide {
                cells.push(Cell::from(vid_pid));
            }
            Row::new(cells)
        }
        TopologyLayout::PathTable => {
            let path = sanitize(&path_breadcrumb(app, node), 80);
            let mut cells = vec![
                Cell::from(path),
                Cell::from(device),
                Cell::from(node_type),
                Cell::from(status),
            ];
            if wide {
                cells.push(Cell::from(vid_pid));
            }
            Row::new(cells)
        }
    }
}

fn fold_marker(entry: &VisibleNode<'_>) -> &'static str {
    if !entry.has_children {
        "· "
    } else if entry.expanded {
        "▾ "
    } else {
        "▸ "
    }
}

fn path_breadcrumb(app: &App, node: &TopologyNode) -> String {
    let chain = app.topology().breadcrumb(&node.path);
    if chain.is_empty() {
        return node.path.clone();
    }
    chain
        .iter()
        .map(|item| item.path.as_str())
        .collect::<Vec<_>>()
        .join(" › ")
}

fn render_details(frame: &mut Frame, app: &App, area: Rect) {
    let node = app.topology_selected_node();
    let device = node
        .and_then(|node| node.device_id)
        .and_then(|id| app.state().device(id));
    device_details::render(frame, app, area, device, node);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shallow_topology_uses_tree_and_deep_topology_uses_path_table() {
        assert_eq!(choose_layout(1, 60), TopologyLayout::Tree);
        assert_eq!(choose_layout(4, 60), TopologyLayout::Tree);
        assert_eq!(choose_layout(5, 60), TopologyLayout::PathTable);
        assert_eq!(choose_layout(4, 24), TopologyLayout::PathTable);
        assert_eq!(choose_layout(8, 160), TopologyLayout::PathTable);
    }
}
