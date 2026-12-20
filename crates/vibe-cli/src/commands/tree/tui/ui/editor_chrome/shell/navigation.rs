#![deny(unsafe_code)]
use super::super::contribution::OutlineNode;
use super::*;
impl EditorShell {
    pub fn next_node(
        editor: &dyn EditorShellContribution,
        current: usize,
        forward: bool,
    ) -> Option<usize> {
        fn collect(nodes: &[OutlineNode], lines: &mut Vec<usize>) {
            for node in nodes {
                lines.push(node.lines.start);
                collect(&node.children, lines);
            }
        }
        let mut lines = vec![];
        collect(&editor.outline(), &mut lines);
        lines.sort_unstable();
        if forward {
            lines.iter().find(|&&line| line > current).or(lines.first())
        } else {
            lines
                .iter()
                .rev()
                .find(|&&line| line < current)
                .or(lines.last())
        }
        .copied()
    }
    pub fn markup_step(editor: &dyn EditorShellContribution, more: bool) -> Option<&'static str> {
        let (levels, index) = editor.markup_levels();
        levels
            .get(if more {
                index.checked_add(1)?
            } else {
                index.checked_sub(1)?
            })
            .map(|l| l.id)
    }
    pub fn declare(editor: &mut dyn EditorShellContribution, lang: &str) -> bool {
        editor
            .region_start()
            .is_some_and(|start| editor.declare_language(start, lang))
    }
}
