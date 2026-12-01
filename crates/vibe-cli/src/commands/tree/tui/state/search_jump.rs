//! Exact, in-memory navigation from the workspace search palette.
use super::{App, DisplayMode, RowNode, VisibleRow};
use crate::commands::tree::tui::flatten::TreeShape;

impl App {
    /// A spec key is an indexed snapshot identity, not a path to execute or open.
    pub(crate) fn search_spec_key(index: usize) -> String {
        format!("in-place:{index}")
    }

    pub(crate) fn select_search_target(&mut self, key: &str) -> bool {
        // Prefer real package IDs, including packages named like the reserved prefix.
        if self.tree.packages.iter().any(|p| p.id == key)
            || self.tree.roots.iter().any(|id| id == key)
            || self
                .tree
                .packages
                .iter()
                .any(|p| p.dependencies.iter().any(|id| id == key))
        {
            self.search_spec = None;
            if !self.rows.iter().any(|r| r.id == key) {
                // Search must escape both folded ancestors and partition/shape filters.
                // These are view-only changes; do not persist a preference or touch disk.
                self.folded.clear();
                self.all_folded = false;
                self.display_mode = DisplayMode::All;
                self.shape = TreeShape::MembersAsRoots;
            }
            self.rebuild();
            return self.select_matching_row(|row| row.id == key);
        }
        let Some(index) = key
            .strip_prefix("in-place:")
            .and_then(|i| i.parse::<usize>().ok())
        else {
            return false;
        };
        if self.tree.in_place_specs.get(index).is_none() {
            return false;
        }
        self.search_spec = Some(index);
        self.rebuild();
        self.select_matching_row(|row| row.node == RowNode::InPlace(index))
    }

    pub(crate) fn select_project_root(&mut self) -> bool {
        let id = self.tree.project.self_coord.clone();
        if self.select_search_target(&id) {
            return true;
        }
        let Some(root) = self.tree.roots.first().cloned() else {
            return false;
        };
        self.select_search_target(&root)
    }

    fn select_matching_row(&mut self, predicate: impl Fn(&VisibleRow) -> bool) -> bool {
        let Some(index) = self.rows.iter().position(predicate) else {
            return false;
        };
        self.table.select(Some(index));
        self.table.scroll_to_selected();
        self.h_offset = 0;
        self.modal_open = false;
        true
    }

    pub(super) fn append_search_spec(&mut self) {
        let Some(index) = self.search_spec else {
            return;
        };
        let Some(spec) = self.tree.in_place_specs.get(index) else {
            return;
        };
        self.rows.push(VisibleRow {
            node: RowNode::InPlace(index),
            id: Self::search_spec_key(index),
            name: format!("{} · {}:{}", spec.address, spec.file, spec.line),
            load: "spec",
            transitive: false,
            condition: false,
            in_static: false,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::tree::model::{Carrier, InPlaceSpec};
    use crate::commands::tree::tui::state::tests::{pkg, tree};

    #[test]
    fn reveals_folded_filtered_node_and_selects_it_exactly() {
        let mut app = App::new(tree(vec![pkg("g/a", &["g/b"]), pkg("g/b", &[])], &["g/a"]));
        app.table.select(Some(0));
        app.toggle_fold_selected();
        app.set_shape(TreeShape::PrunedTree);
        assert!(!app.rows.iter().any(|r| r.id == "g/b"));
        assert!(app.select_search_target("g/b"));
        assert_eq!(app.selected_row().map(|r| r.id.as_str()), Some("g/b"));
        assert!(!app.select_search_target("g/missing"));
    }

    #[test]
    fn spec_jump_selects_real_spec_row_without_opening_a_file() {
        let mut model = tree(vec![], &[]);
        model.in_place_specs.push(InPlaceSpec {
            carrier: Carrier::AtSpec,
            address: "spec://g/a/root#x".into(),
            file: "boot/STATIC.xml".into(),
            line: 42,
            resolved: true,
            target_package: None,
        });
        let mut app = App::new(model);
        assert!(app.rows.is_empty());
        assert!(app.select_search_target("in-place:0"));
        assert_eq!(
            app.selected_row().map(|r| r.node),
            Some(RowNode::InPlace(0))
        );
        app.rebuild();
        assert!(app.rows.iter().any(|r| r.node == RowNode::InPlace(0)));
        assert!(!app.select_search_target("in-place:9"));
    }
}
