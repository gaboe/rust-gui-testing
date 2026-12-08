//! Selectors over the probe list: `id:<id>`, `text:<text>`, `label:<label>`, or a
//! bare string that tries id, then label, then text. A selector must match one
//! probe on screen; a probe a clip hides does not count while another one shows.

use crate::probe::ProbeNode;

enum Kind {
    Id,
    Text,
    Label,
    Bare,
}

/// The index of the one probe `selector` names. Zero or several matches are
/// errors. Among the matches the ones on screen count; when none is on
/// screen and one probe matches, it is the answer and the caller reports it hidden.
pub fn resolve(selector: &str, nodes: &[ProbeNode]) -> Result<usize, String> {
    let found = matches(selector, nodes);
    let shown: Vec<usize> = found
        .iter()
        .copied()
        .filter(|index| !nodes[*index].hidden())
        .collect();
    match (shown.as_slice(), found.as_slice()) {
        ([one], _) | ([], [one]) => Ok(*one),
        ([], []) => Err(format!("`{selector}` matches no probe")),
        ([], many) => Err(format!("`{selector}` matches {}, all hidden", many.len())),
        (many, _) => Err(format!("`{selector}` matches {}", many.len())),
    }
}

fn matches(selector: &str, nodes: &[ProbeNode]) -> Vec<usize> {
    let (kind, value) = match selector.split_once(':') {
        Some(("id", value)) => (Kind::Id, value),
        Some(("text", value)) => (Kind::Text, value),
        Some(("label", value)) => (Kind::Label, value),
        _ => (Kind::Bare, selector),
    };
    let by = |test: &dyn Fn(&ProbeNode) -> bool| {
        nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| test(node))
            .map(|(index, _)| index)
            .collect::<Vec<_>>()
    };
    let by_id = || by(&|n| n.id == value);
    let by_label = || by(&|n| n.label.as_deref() == Some(value));
    let by_text = || by(&|n| n.text.as_deref() == Some(value));
    match kind {
        Kind::Id => by_id(),
        Kind::Label => by_label(),
        Kind::Text => by_text(),
        Kind::Bare => {
            for found in [by_id(), by_label(), by_text()] {
                if !found.is_empty() {
                    return found;
                }
            }
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, point, px, size};

    fn node(id: &str, text: Option<&str>) -> ProbeNode {
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(1.), px(1.)));
        ProbeNode {
            id: id.into(),
            parent: None,
            bounds,
            visible: bounds,
            text: text.map(str::to_owned),
            label: None,
            role: None,
            value: None,
            disabled: false,
            scroll_x: false,
            scroll_y: false,
            scroll_offset: None,
            hit: None,
        }
    }

    #[test]
    fn bare_selector_tries_id_then_text() {
        let nodes = vec![node("inc", Some("Add")), node("name", None)];
        assert_eq!(resolve("inc", &nodes), Ok(0));
        assert_eq!(resolve("Add", &nodes), Ok(0));
        assert!(resolve("missing", &nodes).is_err());
    }

    fn hide(mut node: ProbeNode) -> ProbeNode {
        node.visible = Bounds::new(point(px(0.), px(0.)), size(px(0.), px(0.)));
        node
    }

    #[test]
    fn a_hidden_twin_does_not_count_while_one_shows() {
        let nodes = vec![hide(node("row", Some("x"))), node("row", Some("x"))];
        assert_eq!(resolve("id:row", &nodes), Ok(1));
    }

    #[test]
    fn a_lone_hidden_match_is_still_the_answer() {
        let nodes = vec![hide(node("row", Some("x")))];
        assert_eq!(resolve("id:row", &nodes), Ok(0));
    }

    #[test]
    fn several_hidden_matches_are_an_error() {
        let nodes = vec![hide(node("row", None)), hide(node("row", None))];
        assert_eq!(
            resolve("id:row", &nodes).err().as_deref(),
            Some("`id:row` matches 2, all hidden")
        );
    }

    #[test]
    fn several_matches_are_an_error() {
        let nodes = vec![node("row", Some("x")), node("row", Some("y"))];
        assert_eq!(
            resolve("id:row", &nodes).err().as_deref(),
            Some("`id:row` matches 2")
        );
    }
}
