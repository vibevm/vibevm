specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE");

use super::Artifact;
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum Mark {
    Unvisited,
    Active(usize), // Position on the current DFS stack.
    Complete,
}

/// Returns the members of the first cycle in definition order, or `None` for an
/// acyclic process. Artifact ids must be unique and every need must resolve.
#[specmark::spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE"
)]
pub fn cycle_members(artifacts: &[Artifact]) -> Option<Vec<String>> {
    let indices: HashMap<_, _> = artifacts
        .iter()
        .enumerate()
        .map(|(index, artifact)| (artifact.id.as_ref(), index))
        .collect();
    let mut marks = vec![Mark::Unvisited; artifacts.len()];
    let mut stack = Vec::new();
    for root in 0..artifacts.len() {
        if !matches!(marks[root], Mark::Unvisited) {
            continue;
        }
        marks[root] = Mark::Active(0);
        stack.push((root, 0));
        while let Some((vertex, next_edge)) = stack.last_mut() {
            let Some(need) = artifacts[*vertex].needs.get(*next_edge) else {
                marks[*vertex] = Mark::Complete;
                stack.pop();
                continue;
            };
            *next_edge += 1;
            let child = indices[need.as_ref()];
            match marks[child] {
                Mark::Unvisited => {
                    marks[child] = Mark::Active(stack.len());
                    stack.push((child, 0));
                }
                Mark::Active(start) => {
                    let mut cycle: Vec<_> = stack[start..].iter().map(|&(i, _)| i).collect();
                    cycle.sort_unstable();
                    return Some(
                        cycle
                            .into_iter()
                            .map(|i| artifacts[i].id.to_string())
                            .collect(),
                    );
                }
                Mark::Complete => {}
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(rows: &'static str) -> Vec<Artifact> {
        rows.lines()
            .map(|row| {
                let (id, needs) = row.split_once(':').unwrap();
                Artifact {
                    id: id.into(),
                    patterns: Vec::new(),
                    needs: needs
                        .split(',')
                        .filter(|id| !id.is_empty())
                        .map(Into::into)
                        .collect(),
                }
            })
            .collect()
    }

    #[test]
    #[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#AUTHORED-PROCESS-CYCLE")]
    fn authored_cycle_members_allow_diamond_and_order_back_edge() {
        let mut artifacts = graph("a:b,c\nb:d\nc:d\nd:");
        assert_eq!(cycle_members(&artifacts), None);

        artifacts[3].needs = vec!["a".into()];
        assert_eq!(cycle_members(&artifacts).unwrap(), ["a", "b", "d"]);

        artifacts[3].needs.clear();
        artifacts[2].needs = vec!["c".into()];
        assert_eq!(cycle_members(&artifacts).unwrap(), ["c"]);

        let artifacts = graph("a:c\nb:a\nc:b");
        assert_eq!(cycle_members(&artifacts).unwrap(), ["a", "b", "c"]);
    }
}
