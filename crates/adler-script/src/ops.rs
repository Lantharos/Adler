use adler_scene::{
    Align, Color, Fit, FluidTarget, GraphLine, GraphView, GridCaret, GridView, InkStyle, InkTool,
    LayerKeyboard, LayerPlacement, Level, Listen, Node, PopupPlacement, Scene, ScreenView, Side,
    family,
};

use crate::props::{Props, RichText, parse_color};

pub(crate) enum Op {
    Create(u32),
    Style(u32, Box<Props>),
    Text(u32, String),
    RichText(u32, Box<RichText>),
    Selectable(u32, Color),
    SelectAll(u32),
    Append(u32, u32),
    Insert(u32, u32, u32),
    Remove(u32),
    Mount(u32),
    Listen(u32, Listen),
    Accessibility(u32, adler_scene::Accessibility),
    Image(u32, String, Fit, Option<Color>, bool),
    Represent(u32, u32),
    Popup(u32, PopupPlacement),
    Decoration(u32, u32),
    Sheet(u32, u32, u32),
    Cover(u32, u32),
    Preview(u32, u32),
    Layer(u32, LayerPlacement),
    Ink(u32, Option<InkTool>),
    ShowInk(u32, Vec<u32>, bool),
    Grid(u32, GridView),
    Graph(u32, GraphView),
    Screen(u32, ScreenView),
    Focus(u32, u32, Option<Color>),
    Square(bool),
    Reshape,
}

#[derive(Default)]
pub(crate) struct Pending(pub(crate) Vec<Op>);

pub(crate) fn decode<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    batch: v8::Local<'s, v8::Array>,
    ops: &mut Vec<Op>,
) {
    let len = batch.length();
    let mut index = 0u32;
    let next =
        |scope: &mut v8::PinScope<'s, '_>, index: &mut u32| -> Option<v8::Local<'s, v8::Value>> {
            if *index >= len {
                return None;
            }
            let value = batch.get_index(scope, *index);
            *index += 1;
            value
        };
    while let Some(code_val) = next(scope, &mut index) {
        let Some(code) = code_val.uint32_value(scope) else {
            break;
        };
        let Some(first) = next(scope, &mut index).and_then(|v| v.uint32_value(scope)) else {
            break;
        };
        let op = match code {
            0 => Op::Create(first),
            1 => {
                let Some(style) = next(scope, &mut index) else {
                    break;
                };
                Op::Style(first, Box::new(Props::decode(scope, style)))
            }
            2 => {
                let Some(text) = next(scope, &mut index) else {
                    break;
                };
                Op::Text(first, text.to_rust_string_lossy(scope))
            }
            3 => {
                let Some(child) = next(scope, &mut index).and_then(|v| v.uint32_value(scope))
                else {
                    break;
                };
                Op::Append(first, child)
            }
            4 => {
                let Some(child) = next(scope, &mut index).and_then(|v| v.uint32_value(scope))
                else {
                    break;
                };
                let Some(before) = next(scope, &mut index).and_then(|v| v.uint32_value(scope))
                else {
                    break;
                };
                Op::Insert(first, child, before)
            }
            5 => Op::Remove(first),
            6 => Op::Mount(first),
            7 => {
                let Some(kind) = next(scope, &mut index) else {
                    break;
                };
                Op::Listen(
                    first,
                    match kind.to_rust_string_lossy(scope).as_str() {
                        "drag" => Listen::Drag,
                        "scroll" => Listen::Scroll,
                        "smoothScroll" => Listen::SmoothScroll,
                        "sideways" => Listen::Sideways,
                        "menu" => Listen::Menu,
                        "middleclick" => Listen::MiddleClick,
                        "move" => Listen::Move,
                        "hover" => Listen::Hover,
                        "layout" => Listen::Layout,
                        "visibility" => Listen::Visibility,
                        "files" => Listen::Files,
                        "givefiles" => Listen::GiveFiles,
                        "place" => Listen::Place,
                        "pointer" => Listen::Pointer,
                        _ => Listen::Click,
                    },
                )
            }
            8 => {
                let Some(source) = next(scope, &mut index) else {
                    break;
                };
                let Some(fit) = next(scope, &mut index) else {
                    break;
                };
                let Some(tint) = next(scope, &mut index) else {
                    break;
                };
                let Some(pixelated) = next(scope, &mut index) else {
                    break;
                };
                let source = source.to_rust_string_lossy(scope);
                let fit = match fit.to_rust_string_lossy(scope).as_str() {
                    "contain" => Fit::Contain,
                    _ => Fit::Cover,
                };
                let tint = parse_color(&tint.to_rust_string_lossy(scope));
                Op::Image(first, source, fit, tint, pixelated.is_true())
            }
            9 => {
                let Some(toplevel) = next(scope, &mut index).and_then(|v| v.uint32_value(scope))
                else {
                    break;
                };
                Op::Represent(first, toplevel)
            }
            10 => {
                let Some(side) = next(scope, &mut index) else {
                    break;
                };
                let Some(align) = next(scope, &mut index) else {
                    break;
                };
                let Some(gap) = next(scope, &mut index) else {
                    break;
                };
                let Some(overlap) = next(scope, &mut index) else {
                    break;
                };
                let Some(margin) = next(scope, &mut index) else {
                    break;
                };
                let Some(shift) = next(scope, &mut index) else {
                    break;
                };
                let Some(from_center) = next(scope, &mut index) else {
                    break;
                };
                let Some(grab) = next(scope, &mut index) else {
                    break;
                };
                let Some(parent_press) = next(scope, &mut index) else {
                    break;
                };
                let Some(sheet) = next(scope, &mut index) else {
                    break;
                };
                let Some(fluid) = next(scope, &mut index) else {
                    break;
                };
                let side = side.to_rust_string_lossy(scope);
                let centered = side == "center";
                let side = match side.as_str() {
                    "top" => Side::Top,
                    "left" => Side::Left,
                    "right" => Side::Right,
                    _ => Side::Bottom,
                };
                let align = match align.to_rust_string_lossy(scope).as_str() {
                    "start" => Align::Start,
                    "end" => Align::End,
                    _ => Align::Center,
                };
                Op::Popup(
                    first,
                    PopupPlacement {
                        side,
                        align,
                        gap: gap.number_value(scope).unwrap_or_default() as f32,
                        overlap: overlap.number_value(scope).unwrap_or_default() as f32,
                        margin: margin.uint32_value(scope).unwrap_or_default(),
                        shift: shift.number_value(scope).unwrap_or_default() as f32,
                        from_center: from_center.boolean_value(scope),
                        grab: grab.boolean_value(scope),
                        parent_press: parent_press.boolean_value(scope),
                        sheet: sheet.boolean_value(scope),
                        centered,
                        fluid: if fluid.is_number() {
                            Some(FluidTarget::Track(
                                fluid.number_value(scope).unwrap_or_default() as f32,
                            ))
                        } else if fluid.is_boolean() {
                            Some(if fluid.boolean_value(scope) {
                                FluidTarget::Open
                            } else {
                                FluidTarget::Closed
                            })
                        } else {
                            None
                        },
                    },
                )
            }
            11 => {
                let Some(toplevel) = next(scope, &mut index).and_then(|v| v.uint32_value(scope))
                else {
                    break;
                };
                Op::Decoration(first, toplevel)
            }
            12 => {
                let Some(output) = next(scope, &mut index).and_then(|v| v.uint32_value(scope))
                else {
                    break;
                };
                Op::Cover(first, output)
            }
            15 => {
                let Some(toplevel) = next(scope, &mut index).and_then(|v| v.uint32_value(scope))
                else {
                    break;
                };
                let Some(top) = next(scope, &mut index).and_then(|v| v.uint32_value(scope)) else {
                    break;
                };
                Op::Sheet(first, toplevel, top)
            }
            13 => {
                let Some(toplevel) = next(scope, &mut index).and_then(|v| v.uint32_value(scope))
                else {
                    break;
                };
                Op::Preview(first, toplevel)
            }
            14 => {
                let Some(output) = next(scope, &mut index) else {
                    break;
                };
                let Some(level) = next(scope, &mut index) else {
                    break;
                };
                let Some(edges) = next(scope, &mut index).and_then(|v| v.uint32_value(scope))
                else {
                    break;
                };
                let Some(w) = next(scope, &mut index).and_then(|v| v.uint32_value(scope)) else {
                    break;
                };
                let Some(h) = next(scope, &mut index).and_then(|v| v.uint32_value(scope)) else {
                    break;
                };
                let Some(exclusive_zone) = next(scope, &mut index) else {
                    break;
                };
                let Some(m0) = next(scope, &mut index) else {
                    break;
                };
                let Some(m1) = next(scope, &mut index) else {
                    break;
                };
                let Some(m2) = next(scope, &mut index) else {
                    break;
                };
                let Some(m3) = next(scope, &mut index) else {
                    break;
                };
                let Some(input) = next(scope, &mut index) else {
                    break;
                };
                let Some(p0) = next(scope, &mut index) else {
                    break;
                };
                let Some(p1) = next(scope, &mut index) else {
                    break;
                };
                let Some(p2) = next(scope, &mut index) else {
                    break;
                };
                let Some(p3) = next(scope, &mut index) else {
                    break;
                };
                let Some(keyboard) = next(scope, &mut index) else {
                    break;
                };
                let Some(over_lock) = next(scope, &mut index) else {
                    break;
                };
                let Some(note) = next(scope, &mut index) else {
                    break;
                };
                let output = output.int32_value(scope).unwrap_or(-1);
                let level = match level.to_rust_string_lossy(scope).as_str() {
                    "background" => Level::Background,
                    "bottom" => Level::Bottom,
                    "overlay" => Level::Overlay,
                    _ => Level::Top,
                };
                let keyboard = match keyboard.to_rust_string_lossy(scope).as_str() {
                    "exclusive" => LayerKeyboard::Exclusive,
                    "onDemand" => LayerKeyboard::OnDemand,
                    _ => LayerKeyboard::None,
                };
                Op::Layer(
                    first,
                    LayerPlacement {
                        output: u32::try_from(output).ok(),
                        level,
                        anchor: [1, 8, 2, 4].map(|bit| edges & bit != 0),
                        size: (w, h),
                        exclusive_zone: exclusive_zone.int32_value(scope).unwrap_or_default(),
                        margin: [m0, m1, m2, m3].map(|m| m.int32_value(scope).unwrap_or_default()),
                        input: input.boolean_value(scope),
                        passive: [p0, p1, p2, p3].map(|p| p.int32_value(scope).unwrap_or_default()),
                        keyboard,
                        over_lock: over_lock.boolean_value(scope),
                        board_note: note.uint32_value(scope).unwrap_or_default(),
                    },
                )
            }
            16 => {
                let Some(kind) = next(scope, &mut index) else {
                    break;
                };
                let Some(color) = next(scope, &mut index) else {
                    break;
                };
                let Some(width) = next(scope, &mut index) else {
                    break;
                };
                let Some(opacity) = next(scope, &mut index) else {
                    break;
                };
                let Some(pressure) = next(scope, &mut index) else {
                    break;
                };
                let Some(beneath) = next(scope, &mut index) else {
                    break;
                };
                let Some(erase_radius) = next(scope, &mut index) else {
                    break;
                };
                let kind = kind.to_rust_string_lossy(scope);
                let color = parse_color(&color.to_rust_string_lossy(scope)).unwrap_or_default();
                let pen = (kind == "pen").then_some(InkStyle {
                    color,
                    width: width.number_value(scope).unwrap_or_default() as f32,
                    pressure: pressure.boolean_value(scope),
                    opacity: opacity.number_value(scope).unwrap_or(1.0) as f32,
                });
                Op::Ink(
                    first,
                    (kind != "none").then_some(InkTool {
                        pen,
                        beneath: beneath.boolean_value(scope),
                        erase_radius: erase_radius.number_value(scope).unwrap_or_default() as f32,
                    }),
                )
            }
            17 => {
                let Some(shown) = next(scope, &mut index) else {
                    break;
                };
                let Some(list_val) = next(scope, &mut index) else {
                    break;
                };
                let Ok(list) = v8::Local::<v8::Array>::try_from(list_val) else {
                    continue;
                };
                let strokes = (0..list.length())
                    .filter_map(|i| list.get_index(scope, i)?.uint32_value(scope))
                    .collect();
                Op::ShowInk(first, strokes, shown.boolean_value(scope))
            }
            18 => {
                let Some(role) = next(scope, &mut index) else {
                    break;
                };
                let Some(label) = next(scope, &mut index) else {
                    break;
                };
                let Some(disabled) = next(scope, &mut index) else {
                    break;
                };
                let Some(checked) = next(scope, &mut index) else {
                    break;
                };
                let Some(hidden) = next(scope, &mut index) else {
                    break;
                };
                let Some(focusable) = next(scope, &mut index) else {
                    break;
                };
                let Some(value) = next(scope, &mut index) else {
                    break;
                };
                Op::Accessibility(
                    first,
                    adler_scene::Accessibility {
                        role: role.to_rust_string_lossy(scope),
                        label: label.to_rust_string_lossy(scope),
                        disabled: disabled.boolean_value(scope),
                        checked: match checked.int32_value(scope) {
                            Some(0) => Some(false),
                            Some(1) => Some(true),
                            _ => None,
                        },
                        hidden: hidden.boolean_value(scope),
                        focusable: focusable.boolean_value(scope),
                        value: value.to_rust_string_lossy(scope),
                    },
                )
            }
            19 => {
                let Some(ring) = next(scope, &mut index).and_then(|v| v.uint32_value(scope)) else {
                    break;
                };
                let Some(color) = next(scope, &mut index) else {
                    break;
                };
                Op::Focus(first, ring, parse_color(&color.to_rust_string_lossy(scope)))
            }
            20 => Op::Square(first != 0),
            21 => {
                let Some(spans) = next(scope, &mut index) else {
                    break;
                };
                Op::RichText(first, Box::new(RichText::decode(scope, spans)))
            }
            22 => {
                let Some(color) = next(scope, &mut index) else {
                    break;
                };
                let color = parse_color(&color.to_rust_string_lossy(scope));
                Op::Selectable(first, color.unwrap_or_default())
            }
            23 => Op::SelectAll(first),
            24 => {
                let mut values = [v8::undefined(scope).into(); 5];
                for value in &mut values {
                    if let Some(given) = next(scope, &mut index) {
                        *value = given;
                    }
                }
                let [grid, name, size, line_height, caret] = values;
                let name = name.to_rust_string_lossy(scope);
                Op::Grid(
                    first,
                    GridView {
                        grid: grid.uint32_value(scope).unwrap_or_default(),
                        family: Some(family(&name)).filter(|name| !name.is_empty()),
                        size: size.number_value(scope).unwrap_or_default() as f32,
                        line_height: line_height.number_value(scope).unwrap_or_default() as f32,
                        caret: match caret.to_rust_string_lossy(scope).as_str() {
                            "hollow" => GridCaret::Hollow,
                            "hidden" => GridCaret::Hidden,
                            _ => GridCaret::Solid,
                        },
                    },
                )
            }
            25 => {
                let mut values = [v8::undefined(scope).into(); 6];
                for value in &mut values {
                    if let Some(given) = next(scope, &mut index) {
                        *value = given;
                    }
                }
                let [points, most, count, width, slides, lines] = values;
                let mut drawn = Vec::new();
                for _ in 0..lines.uint32_value(scope).unwrap_or_default() {
                    let (Some(color), Some(fill), Some(values)) = (
                        next(scope, &mut index),
                        next(scope, &mut index),
                        next(scope, &mut index),
                    ) else {
                        break;
                    };
                    drawn.push(GraphLine {
                        values: floats(values),
                        color: parse_color(&color.to_rust_string_lossy(scope)).unwrap_or_default(),
                        fill: fill.number_value(scope).unwrap_or_default() as f32,
                    });
                }
                Op::Graph(
                    first,
                    GraphView {
                        lines: drawn,
                        points: points.uint32_value(scope).unwrap_or_default(),
                        most: most.number_value(scope).unwrap_or_default() as f32,
                        count: count.uint32_value(scope).unwrap_or_default(),
                        width: width.number_value(scope).unwrap_or_default() as f32,
                        slides: slides.boolean_value(scope),
                    },
                )
            }
            26 => {
                let Some(screen) = next(scope, &mut index).and_then(|v| v.uint32_value(scope))
                else {
                    break;
                };
                let Some(fits) = next(scope, &mut index) else {
                    break;
                };
                Op::Screen(
                    first,
                    ScreenView {
                        screen,
                        fits: fits.boolean_value(scope),
                    },
                )
            }
            _ => break,
        };
        ops.push(op);
    }
}

fn floats(values: v8::Local<v8::Value>) -> Vec<f32> {
    let Ok(values) = v8::Local::<v8::Float32Array>::try_from(values) else {
        return Vec::new();
    };
    let mut floats = vec![0.0; values.length()];
    values.copy_contents(bytemuck::cast_slice_mut(&mut floats));
    floats
}

#[derive(Clone, Copy)]
pub(crate) enum Detached {
    Decoration(u32),
    Sheet(u32, u32),
    Cover(u32),
    Layer(LayerPlacement),
}

impl Detached {
    pub(crate) fn attach(self, scene: &mut Scene, node: Node, id: u32) {
        match self {
            Self::Decoration(toplevel) => scene.add_decoration(node, toplevel),
            Self::Sheet(toplevel, top) => scene.add_sheet(node, toplevel, top),
            Self::Cover(output) => scene.add_cover(node, output),
            Self::Layer(placement) => scene.place_layer(node, id, placement),
        }
    }
}
