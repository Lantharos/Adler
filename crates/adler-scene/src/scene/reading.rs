use accesskit::{
    Action, Node as Accessible, NodeId, Rect, Role, TextDirection, TextPosition, TextSelection,
};

use crate::{Node, Read, ReadPlace, ReadRun, Scene};

/// How many runs a text can have, which their ids count after those of the nodes.
const RUNS: u32 = 20;

/// The id of a piece of the text in a node. It can't be the one of a node, which never sets the top bit.
fn run_id(text: NodeId, run: usize) -> NodeId {
    NodeId(1 << 63 | (text.0 & u64::from(u32::MAX)) << RUNS | run as u64)
}

/// The place in a text that a position stands for.
pub fn read_place(position: &TextPosition) -> ReadPlace {
    ReadPlace {
        run: (position.node.0 & ((1 << RUNS) - 1)) as usize,
        character: position.character_index,
    }
}

fn accessible_run(run: &ReadRun, [x, y, width, height]: [f32; 4]) -> Accessible {
    let mut node = Accessible::new(Role::TextRun);
    let rect = if run.places.is_empty() {
        [x, y, width, height]
    } else {
        let [left, top, width, height] = run.rect;
        node.set_character_positions(run.places.iter().map(|[at, _]| *at).collect::<Vec<_>>());
        node.set_character_widths(run.places.iter().map(|[_, wide]| *wide).collect::<Vec<_>>());
        [x + left, y + top, width, height]
    };
    let [x, y, width, height] = rect.map(f64::from);
    node.set_bounds(Rect::new(x, y, x + width, y + height));
    node.set_value(run.text.as_str());
    node.set_character_lengths(run.lengths.as_slice());
    node.set_word_starts(run.words.as_slice());
    node.set_text_direction(if run.right_to_left {
        TextDirection::RightToLeft
    } else {
        TextDirection::LeftToRight
    });
    node
}

impl Scene {
    /// Says what someone writes in a field that is drawn with texts of its own, and where its caret is.
    pub fn set_field(&mut self, field: Option<(Node, Read)>) {
        if self.field != field {
            let changed = field
                .as_ref()
                .or(self.field.as_ref())
                .map(|(node, _)| *node);
            self.field = field;
            if let Some(node) = changed.filter(|node| self.tree.get_node_context(node.0).is_some())
            {
                self.touch(node.0);
            }
        }
    }

    /// The box that the caret of such a field is in.
    pub(super) fn field_box(&self) -> Option<(Node, &Read)> {
        let (caret, read) = self.field.as_ref()?;
        let inside = self.lineage(Some(caret.0)).into_iter().find(|&id| {
            self.tree
                .get_node_context(id)
                .and_then(|data| data.accessibility.as_deref())
                .is_some_and(|info| info.role == "textbox")
        })?;
        Some((Node(inside), read))
    }

    /// Adds what a text box says to the last of the nodes.
    pub(super) fn read_text(
        &self,
        nodes: &mut Vec<(NodeId, Accessible)>,
        read: &Read,
        rect: [f32; 4],
    ) {
        let (key, text) = nodes.last_mut().expect("the text box was added");
        let key = *key;
        if read.several_lines && text.role() == Role::TextInput {
            text.set_role(Role::MultilineTextInput);
        }
        if read.read_only {
            text.set_read_only();
        } else {
            text.add_action(Action::ReplaceSelectedText);
        }
        text.add_action(Action::SetTextSelection);
        if let Some(selection) = read.selection {
            let [anchor, focus] = selection.map(|place| TextPosition {
                node: run_id(key, place.run),
                character_index: place.character,
            });
            text.set_text_selection(TextSelection { anchor, focus });
        }
        text.set_children(
            (0..read.runs.len())
                .map(|run| run_id(key, run))
                .collect::<Vec<_>>(),
        );
        for (index, run) in read.runs.iter().enumerate() {
            let mut node = accessible_run(run, rect);
            if run.goes_on {
                node.set_next_on_line(run_id(key, index + 1));
            }
            if index > 0 && read.runs[index - 1].goes_on {
                node.set_previous_on_line(run_id(key, index - 1));
            }
            nodes.push((run_id(key, index), node));
        }
    }
}
