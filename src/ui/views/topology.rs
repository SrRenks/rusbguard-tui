use std::collections::BTreeSet;

use crate::domain::topology::TopologyNode;
use crate::domain::topology::TopologyNodeKind;
use crate::ui::app::App;

const MAX_TREE_DEPTH: usize = 4;
const TREE_INDENT_WIDTH: u16 = 4;
const TREE_MIN_LABEL_WIDTH: u16 = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopologyLayout {
    Tree,
    PathTable,
}

pub struct TreeRow<'a> {
    pub node: &'a TopologyNode,
    pub prefix: String,
    pub has_children: bool,
    pub expanded: bool,
    pub context: bool,
}

pub fn choose_layout(max_depth: usize, width: u16) -> TopologyLayout {
    let indent = max_depth.saturating_sub(1) as u16 * TREE_INDENT_WIDTH;
    if max_depth <= MAX_TREE_DEPTH && indent + TREE_MIN_LABEL_WIDTH <= width {
        TopologyLayout::Tree
    } else {
        TopologyLayout::PathTable
    }
}

pub fn tree_rows(app: &App) -> Vec<TreeRow<'_>> {
    let collapsed = app.topology_collapsed();
    let mut rows = Vec::new();
    if app.device_filtering_active() {
        let roots: Vec<&TopologyNode> = app
            .topology()
            .roots
            .iter()
            .filter(|node| subtree_matches(app, node))
            .collect();
        let mut guides = Vec::new();
        collect_filtered(app, &roots, &mut guides, &mut rows);
        return rows;
    }
    let mut guides = Vec::new();
    let roots: Vec<&TopologyNode> = app.topology().roots.iter().collect();
    collect(app, &roots, collapsed, &mut guides, &mut rows);
    rows
}

fn subtree_matches(app: &App, node: &TopologyNode) -> bool {
    app.topology_node_matches_visible_filters(node)
        || node
            .children
            .iter()
            .any(|child| subtree_matches(app, child))
}

fn collect_filtered<'a>(
    app: &App,
    nodes: &[&'a TopologyNode],
    guides: &mut Vec<bool>,
    rows: &mut Vec<TreeRow<'a>>,
) {
    let total = nodes.len();
    for (index, node) in nodes.iter().enumerate() {
        let node: &'a TopologyNode = node;
        let mut children: Vec<&'a TopologyNode> = node
            .children
            .iter()
            .filter(|child| subtree_matches(app, child))
            .collect();
        app.sort_topology_nodes(&mut children);
        let direct = app.topology_node_matches_visible_filters(node);
        let has_children = !children.is_empty();
        let is_last = index + 1 == total;
        rows.push(TreeRow {
            node,
            prefix: guide_prefix(guides, is_last, has_children, true),
            has_children,
            expanded: true,
            context: !direct,
        });
        if has_children {
            guides.push(is_last);
            collect_filtered(app, &children, guides, rows);
            guides.pop();
        }
    }
}

fn collect<'a>(
    app: &App,
    nodes: &[&'a TopologyNode],
    collapsed: &BTreeSet<String>,
    guides: &mut Vec<bool>,
    rows: &mut Vec<TreeRow<'a>>,
) {
    let total = nodes.len();
    for (index, node) in nodes.iter().enumerate() {
        let node: &'a TopologyNode = node;
        let is_last = index + 1 == total;
        let has_children = node.has_children();
        let expanded = has_children && !collapsed.contains(&node.path);
        rows.push(TreeRow {
            node,
            prefix: guide_prefix(guides, is_last, has_children, expanded),
            has_children,
            expanded,
            context: false,
        });
        if expanded {
            guides.push(is_last);
            let mut children: Vec<&'a TopologyNode> = node.children.iter().collect();
            app.sort_topology_nodes(&mut children);
            collect(app, &children, collapsed, guides, rows);
            guides.pop();
        }
    }
}

fn guide_prefix(guides: &[bool], is_last: bool, has_children: bool, expanded: bool) -> String {
    let mut prefix = String::new();
    for &ancestor_is_last in guides {
        prefix.push_str(if ancestor_is_last { "    " } else { "│   " });
    }
    prefix.push_str(if is_last { "└── " } else { "├── " });
    if has_children {
        prefix.push_str(if expanded { "[-] " } else { "[+] " });
    }
    prefix
}

pub fn node_tag(kind: TopologyNodeKind) -> &'static str {
    if matches!(kind, TopologyNodeKind::Hub) {
        " [hub]"
    } else {
        ""
    }
}

pub fn fold_marker(has_children: bool, expanded: bool) -> &'static str {
    match (has_children, expanded) {
        (false, _) => "",
        (true, true) => "[-] ",
        (true, false) => "[+] ",
    }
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

    #[test]
    fn guide_prefix_uses_tree_connectors_and_fold_markers() {
        assert_eq!(guide_prefix(&[], false, true, true), "├── [-] ");
        assert_eq!(guide_prefix(&[false], true, false, false), "│   └── ");
        assert_eq!(guide_prefix(&[true], false, true, false), "    ├── [+] ");
        assert_eq!(node_tag(TopologyNodeKind::RootHub), "");
        assert_eq!(node_tag(TopologyNodeKind::Hub), " [hub]");
        assert_eq!(node_tag(TopologyNodeKind::Device), "");
        assert_eq!(node_tag(TopologyNodeKind::Composite), "");
        assert_eq!(node_tag(TopologyNodeKind::Unverified), "");
        assert_eq!(fold_marker(true, true), "[-] ");
        assert_eq!(fold_marker(true, false), "[+] ");
        assert_eq!(fold_marker(false, true), "");
    }
}
