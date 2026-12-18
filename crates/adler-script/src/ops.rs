use adler_scene::{
    Align, Color, Fit, FluidTarget, InkStyle, InkTool, LayerKeyboard, LayerPlacement, Level,
    Listen, Node, PopupPlacement, Scene, Side,
};

use crate::props::{Props, parse_color};

pub(crate) enum Op {
    Create(u32),
    Style(u32, Box<Props>),
    Text(u32, String),
    Append(u32, u32),
    Insert(u32, u32, u32),
    Remove(u32),
    Mount(u32),
    Listen(u32, Listen),
    Image(u32, String, Fit, Option<Color>),
    Represent(u32, u32),
    Popup(u32, PopupPlacement),
    Decoration(u32, u32),
    Sheet(u32, u32, u32),
    Cover(u32, u32),
    Preview(u32, u32),
    Layer(u32, LayerPlacement),
    Ink(u32, Option<InkTool>),
    ShowInk(u32, Vec<u32>, bool),
}

#[derive(Default)]
pub(crate) struct Pending(pub(crate) Vec<Op>);

pub(crate) fn decode<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    batch: v8::Local<'s, v8::Array>,
    ops: &mut Vec<Op>,
) {
    let items: Vec<_> = (0..batch.length())
        .map(|index| batch.get_index(scope, index).expect("ops are dense"))
        .collect();
    let mut items = items.into_iter();
    while let Some(code) = items.next() {
        let mut next = || items.next().expect("every op carries its arguments");
        let code = number(scope, code);
        let first = number(scope, next());
        ops.push(match code {
            0 => Op::Create(first),
            1 => Op::Style(first, Box::new(Props::decode(scope, next()))),
            2 => Op::Text(first, next().to_rust_string_lossy(scope)),
            3 => Op::Append(first, number(scope, next())),
            4 => {
                let child = number(scope, next());
                Op::Insert(first, child, number(scope, next()))
            }
            5 => Op::Remove(first),
            6 => Op::Mount(first),
            7 => Op::Listen(
                first,
                match next().to_rust_string_lossy(scope).as_str() {
                    "drag" => Listen::Drag,
                    "scroll" => Listen::Scroll,
                    "menu" => Listen::Menu,
                    "middleclick" => Listen::MiddleClick,
                    "move" => Listen::Move,
                    "hover" => Listen::Hover,
                    "layout" => Listen::Layout,
                    "files" => Listen::Files,
                    "givefiles" => Listen::GiveFiles,
                    _ => Listen::Click,
                },
            ),
            8 => {
                let source = next().to_rust_string_lossy(scope);
                let fit = match next().to_rust_string_lossy(scope).as_str() {
                    "contain" => Fit::Contain,
                    _ => Fit::Cover,
                };
                let tint = parse_color(&next().to_rust_string_lossy(scope));
                Op::Image(first, source, fit, tint)
            }
            9 => Op::Represent(first, number(scope, next())),
            10 => {
                let side = match next().to_rust_string_lossy(scope).as_str() {
                    "top" => Side::Top,
                    "left" => Side::Left,
                    "right" => Side::Right,
                    _ => Side::Bottom,
                };
                let align = match next().to_rust_string_lossy(scope).as_str() {
                    "start" => Align::Start,
                    "end" => Align::End,
                    _ => Align::Center,
                };
                let gap = next().number_value(scope).unwrap_or_default() as f32;
                let overlap = next().number_value(scope).unwrap_or_default() as f32;
                let shift = next().number_value(scope).unwrap_or_default() as f32;
                let from_center = next().boolean_value(scope);
                let grab = next().boolean_value(scope);
                let fluid = next();
                Op::Popup(
                    first,
                    PopupPlacement {
                        side,
                        align,
                        gap,
                        overlap,
                        shift,
                        from_center,
                        grab,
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
            11 => Op::Decoration(first, number(scope, next())),
            12 => Op::Cover(first, number(scope, next())),
            15 => Op::Sheet(first, number(scope, next()), number(scope, next())),
            13 => Op::Preview(first, number(scope, next())),
            14 => {
                let output = next().int32_value(scope).unwrap_or(-1);
                let level = match next().to_rust_string_lossy(scope).as_str() {
                    "background" => Level::Background,
                    "bottom" => Level::Bottom,
                    "overlay" => Level::Overlay,
                    _ => Level::Top,
                };
                let edges = number(scope, next());
                let size = (number(scope, next()), number(scope, next()));
                let exclusive_zone = next().int32_value(scope).unwrap_or_default();
                let margin = [(); 4].map(|()| next().int32_value(scope).unwrap_or_default());
                let input = next().boolean_value(scope);
                let keyboard = match next().to_rust_string_lossy(scope).as_str() {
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
                        size,
                        exclusive_zone,
                        margin,
                        input,
                        keyboard,
                        over_lock: next().boolean_value(scope),
                    },
                )
            }
            16 => {
                let kind = next().to_rust_string_lossy(scope);
                let color = parse_color(&next().to_rust_string_lossy(scope)).unwrap_or_default();
                let width = next().number_value(scope).unwrap_or_default() as f32;
                let opacity = next().number_value(scope).unwrap_or(1.0) as f32;
                let pressure = next().boolean_value(scope);
                let beneath = next().boolean_value(scope);
                let erase_radius = next().number_value(scope).unwrap_or_default() as f32;
                let pen = (kind == "pen").then_some(InkStyle {
                    color,
                    width,
                    pressure,
                    opacity,
                });
                Op::Ink(
                    first,
                    (kind != "none").then_some(InkTool {
                        pen,
                        beneath,
                        erase_radius,
                    }),
                )
            }
            17 => {
                let shown = next().boolean_value(scope);
                let list = v8::Local::<v8::Array>::try_from(next()).expect("strokes are a list");
                let strokes = (0..list.length())
                    .filter_map(|index| {
                        let value = list.get_index(scope, index)?;
                        value.uint32_value(scope)
                    })
                    .collect();
                Op::ShowInk(first, strokes, shown)
            }
            unknown => panic!("Adler's script host sent op {unknown}"),
        });
    }
}

fn number(scope: &mut v8::PinScope, value: v8::Local<v8::Value>) -> u32 {
    value.uint32_value(scope).expect("node ids are numbers")
}

#[derive(Clone, Copy)]
pub(crate) enum Detached {
    Decoration(u32),
    Sheet(u32, u32),
    Cover(u32),
    Layer(LayerPlacement),
}

impl Detached {
    pub(crate) fn attach(self, scene: &mut Scene, node: Node) {
        match self {
            Self::Decoration(toplevel) => scene.add_decoration(node, toplevel),
            Self::Sheet(toplevel, top) => scene.add_sheet(node, toplevel, top),
            Self::Cover(output) => scene.add_cover(node, output),
            Self::Layer(placement) => scene.place_layer(node, placement),
        }
    }
}
