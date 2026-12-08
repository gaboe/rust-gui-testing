//! The element tree every backend dumps, schema `rust-gui-testing/tree@1`.

use serde::{Deserialize, Serialize};

/// Schema tag written into every tree file.
pub const SCHEMA: &str = "rust-gui-testing/tree@1";

/// One dump of the element tree at a named step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tree {
    pub schema: String,
    /// The backend that wrote it: `nsh` or `gpui`.
    pub backend: String,
    /// The name of the `tree` step.
    pub step: String,
    /// The window's size in logical points: the area every `frame` is measured against.
    pub viewport: Viewport,
    pub nodes: Vec<Node>,
}

/// The window's size in logical points.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Viewport {
    pub w: f64,
    pub h: f64,
}

impl Tree {
    /// A tree of `backend` taken at `step` in a window of `viewport`.
    pub fn new(backend: &str, step: &str, viewport: Viewport, nodes: Vec<Node>) -> Self {
        Tree {
            schema: SCHEMA.to_owned(),
            backend: backend.to_owned(),
            step: step.to_owned(),
            viewport,
            nodes,
        }
    }

    /// Every node, parents before their children.
    pub fn walk(&self) -> Vec<&Node> {
        fn visit<'a>(nodes: &'a [Node], out: &mut Vec<&'a Node>) {
            for node in nodes {
                out.push(node);
                visit(&node.children, out);
            }
        }
        let mut out = Vec::new();
        visit(&self.nodes, &mut out);
        out
    }
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// One view or probe. Absent optional fields are left out of the JSON.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Node {
    /// The backend's id: an nsh `NodeId` or the probe's name.
    pub id: String,
    /// The view kind, for example `View`, `Text` or `Input`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// `[x, y, width, height]` in logical points from the window's origin. A
    /// backend that clips (GPUI) writes the visible part: the frame cut to
    /// the area its parents show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<[f64; 4]>,
    /// The backend's selectors cannot reach the node: an ancestor clips all of
    /// it, it is invisible, or the backend's selectors do not see it. Steps
    /// refuse it.
    /// For nsh, `false` means the node is in its screen model, which includes
    /// content the user can scroll to, so it may lie outside the visible part
    /// of a scroll view. For GPUI this is the clipped visible rect.
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub selected: bool,
    /// Painted outside its parent's subtree (a popover or a menu). Only a
    /// backend that can tell sets it; GPUI never does.
    #[serde(default, skip_serializing_if = "is_false")]
    pub deferred: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOLDEN: &str = r#"{
  "schema": "rust-gui-testing/tree@1",
  "backend": "nsh",
  "step": "press id:inc",
  "viewport": { "w": 390.0, "h": 844.0 },
  "nodes": [
    {
      "id": "11",
      "kind": "View",
      "testId": "inc",
      "role": "button",
      "label": "Add",
      "name": "Add",
      "frame": [0.0, 34.0, 390.0, 17.0],
      "hidden": false,
      "disabled": false,
      "selected": false,
      "children": [
        { "id": "17", "kind": "Text", "text": "Count: 1", "frame": [0.0, 0.0, 10.0, 17.0], "hidden": false, "disabled": false, "selected": false }
      ]
    }
  ]
}"#;

    #[test]
    fn golden_tree_round_trips() {
        let tree: Tree = serde_json::from_str(GOLDEN).expect("golden parses");
        assert_eq!(tree.schema, SCHEMA);
        assert_eq!(tree.viewport, Viewport { w: 390.0, h: 844.0 });
        let back = serde_json::to_string(&tree).expect("serializes");
        let again: Tree = serde_json::from_str(&back).expect("reparses");
        assert_eq!(again, tree);
        let texts: Vec<&str> = tree
            .walk()
            .iter()
            .filter_map(|n| n.text.as_deref())
            .collect();
        assert_eq!(texts, ["Count: 1"]);
    }

    #[test]
    fn absent_optional_fields_are_left_out() {
        let node = Node {
            id: "3".into(),
            kind: "View".into(),
            ..Node::default()
        };
        let json = serde_json::to_value(&node).expect("serializes");
        let object = json.as_object().expect("object");
        assert!(!object.contains_key("testId"));
        assert!(!object.contains_key("frame"));
        assert!(!object.contains_key("children"));
        assert!(object.contains_key("hidden"));
    }
}
