//! Selectors over the probe list: `id:<id>`, `text:<text>`, `label:<label>`, or a
//! bare string that tries id, then label, then text. A selector must match one probe.

use crate::probe::ProbeNode;

enum Kind {
    Id,
    Text,
    Label,
    Bare,
}

/// The one probe `selector` names. Zero or several matches are errors.
pub fn resolve<'a>(selector: &str, nodes: &'a [ProbeNode]) -> Result<&'a ProbeNode, String> {
    let found = matches(selector, nodes);
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(format!("`{selector}` matches no probe")),
        many => Err(format!("`{selector}` matches {}", many.len())),
    }
}

fn matches<'a>(selector: &str, nodes: &'a [ProbeNode]) -> Vec<&'a ProbeNode> {
    let (kind, value) = match selector.split_once(':') {
        Some(("id", value)) => (Kind::Id, value),
        Some(("text", value)) => (Kind::Text, value),
        Some(("label", value)) => (Kind::Label, value),
        _ => (Kind::Bare, selector),
    };
    let by_id = || nodes.iter().filter(|n| n.id == value).collect::<Vec<_>>();
    let by_label = || {
        nodes
            .iter()
            .filter(|n| n.label.as_deref() == Some(value))
            .collect::<Vec<_>>()
    };
    let by_text = || {
        nodes
            .iter()
            .filter(|n| n.text.as_deref() == Some(value))
            .collect::<Vec<_>>()
    };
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
        ProbeNode {
            id: id.into(),
            parent: None,
            bounds: Bounds::new(point(px(0.), px(0.)), size(px(1.), px(1.))),
            text: text.map(str::to_owned),
            label: None,
            role: None,
            disabled: false,
            deferred: false,
        }
    }

    #[test]
    fn bare_selector_tries_id_then_text() {
        let nodes = vec![node("inc", Some("Add")), node("name", None)];
        assert_eq!(resolve("inc", &nodes).map(|n| n.id.as_str()), Ok("inc"));
        assert_eq!(resolve("Add", &nodes).map(|n| n.id.as_str()), Ok("inc"));
        assert!(resolve("missing", &nodes).is_err());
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
