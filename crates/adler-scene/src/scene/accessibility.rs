use crate::{Listen, Node, Scene};
use accesskit::{Action, Node as Accessible, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use std::collections::HashMap;
use taffy::TraversePartialTree;

#[derive(Default, PartialEq, Eq)]
pub struct Accessibility {
    pub role: String,
    pub label: String,
    pub value: String,
    pub checked: Option<bool>,
    pub disabled: bool,
    pub hidden: bool,
    pub focusable: bool,
}

pub struct AccessibleTree {
    pub update: TreeUpdate,
    pub actions: HashMap<NodeId, Node>,
}

impl Accessibility {
    fn role(&self, click: bool) -> Role {
        match self.role.as_str() {
            "button" => Role::Button,
            "checkbox" => Role::CheckBox,
            "switch" => Role::Switch,
            "heading" => Role::Heading,
            "image" => Role::Image,
            "link" => Role::Link,
            "list" => Role::List,
            "listitem" => Role::ListItem,
            "menuitem" => Role::MenuItem,
            "slider" => Role::Slider,
            "group" => Role::Group,
            "label" => Role::Label,
            "textbox" => Role::TextInput,
            "radio" => Role::RadioButton,
            "dialog" => Role::Dialog,
            "menu" => Role::Menu,
            "progress" => Role::ProgressIndicator,
            _ if click => Role::Button,
            _ => Role::Label,
        }
    }
}

impl Scene {
    pub fn set_accessibility(&mut self, node: Node, info: Accessibility) {
        let data = self.data_mut(node);
        if data.accessibility.as_deref() != Some(&info) {
            data.accessibility = Some(Box::new(info));
            self.touch(node.0);
        }
    }

    pub fn accessible_tree(&self, title: &str, size: (u32, u32)) -> AccessibleTree {
        let root = NodeId(self.root.into());
        let mut window = Accessible::new(Role::Window);
        window.set_label(title);
        window.set_bounds(Rect::new(0., 0., size.0.into(), size.1.into()));
        let mut nodes = vec![(root, window)];
        let mut actions = HashMap::new();
        let mut focus = root;
        let defaults = Accessibility::default();
        let mut names = HashMap::<usize, String>::new();
        let field = self.field_box();
        let mut pending = vec![(self.root, 0usize, None)];
        while let Some((id, mut parent, mut control)) = pending.pop() {
            let Some(data) = self.tree.get_node_context(id) else {
                continue;
            };
            let info = data.accessibility.as_deref().unwrap_or(&defaults);
            if info.hidden || data.visual.opacity <= 0. {
                continue;
            }
            let text = data.text.as_ref().map_or("", |t| t.content.as_str());
            let click = data.states.listens.has(Listen::Click);
            if id != self.root
                && (click || !text.is_empty() || data.accessibility.is_some())
                && let Some([x, y, w, h]) = self.rect(Node(id))
                && w > 0.
                && h > 0.
            {
                let key = NodeId(id.into());
                let mut node = Accessible::new(info.role(click));
                node.set_bounds(Rect::new(
                    x.into(),
                    y.into(),
                    (x + w).into(),
                    (y + h).into(),
                ));
                let label = if info.label.is_empty() {
                    text
                } else {
                    &info.label
                };
                if click {
                    control = label.is_empty().then_some(nodes.len());
                } else if let Some(index) = control
                    && !label.is_empty()
                {
                    let name = names.entry(index).or_default();
                    if !name.is_empty() {
                        name.push(' ');
                    }
                    name.push_str(label);
                    control = None;
                }
                if !label.is_empty() {
                    if node.role() == Role::Label {
                        node.set_value(label);
                    } else {
                        node.set_label(label);
                    }
                }
                if !info.value.is_empty() {
                    node.set_value(info.value.as_str());
                }
                if self.focus == Some(id) {
                    focus = key;
                }
                if let Some(checked) = info.checked {
                    node.set_toggled(checked.into());
                }
                if info.disabled {
                    node.set_disabled();
                }
                if info.focusable && !info.disabled {
                    node.add_action(Action::Focus);
                    actions.insert(key, Node(id));
                }
                if click && !info.disabled {
                    node.add_action(Action::Click);
                    actions.insert(key, Node(id));
                }
                nodes[parent].1.push_child(key);
                parent = nodes.len();
                nodes.push((key, node));
                let drawn = self.drawings.get(&id).map(|drawn| drawn.borrow().read());
                let typed = field.and_then(|(node, read)| (node.0 == id).then_some(read));
                if let Some(read) = drawn.as_ref().or(typed) {
                    actions.insert(key, Node(id));
                    self.read_text(&mut nodes, read, [x, y, w, h]);
                    continue;
                }
            }
            for index in (0..self.tree.child_count(id)).rev() {
                pending.push((self.tree.get_child_id(id, index), parent, control));
            }
        }
        for (index, name) in names {
            nodes[index].1.set_label(name);
        }
        let mut tree = TreeInfo::new(root);
        tree.toolkit_name = Some("Adler".into());
        AccessibleTree {
            update: TreeUpdate {
                nodes,
                tree: Some(tree),
                tree_id: TreeId::ROOT,
                focus,
            },
            actions,
        }
    }

    pub fn clickable_at_center(&self, node: Node) -> bool {
        let Some([x, y, w, h]) = self.rect(node) else {
            return false;
        };
        let mut hit = self.hit_at(self.root(), [x + w * 0.5, y + h * 0.5]);
        while let Some(id) = hit {
            if id == node.0 {
                return true;
            }
            if self
                .tree
                .get_node_context(id)
                .is_some_and(|n| n.states.listens.has(Listen::Click))
            {
                break;
            }
            hit = self.tree.parent(id);
        }
        false
    }
}
