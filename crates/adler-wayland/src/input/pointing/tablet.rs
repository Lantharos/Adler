use std::collections::HashMap;

use wayland_client::backend::ObjectId;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
};
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1::WpCursorShapeDeviceV1;
use wayland_protocols::wp::tablet::zv2::client::{
    zwp_tablet_manager_v2::ZwpTabletManagerV2,
    zwp_tablet_pad_group_v2::{self, ZwpTabletPadGroupV2},
    zwp_tablet_pad_ring_v2::ZwpTabletPadRingV2,
    zwp_tablet_pad_strip_v2::ZwpTabletPadStripV2,
    zwp_tablet_pad_v2::{self, ZwpTabletPadV2},
    zwp_tablet_seat_v2::{self, ZwpTabletSeatV2},
    zwp_tablet_tool_v2::{self, ZwpTabletToolV2},
    zwp_tablet_v2::ZwpTabletV2,
};

use crate::input::{InputEvent, Pen, PointerButton};
use crate::state::State;
use crate::surface::pane::SurfaceId;

const FULL_PRESSURE: f32 = 65535.0;

struct Tool {
    eraser: bool,
    cursor: WpCursorShapeDeviceV1,
}

#[derive(Default)]
struct Stroke {
    surface: Option<SurfaceId>,
    at: Option<(f32, f32)>,
    pressure: f32,
    touching: Option<bool>,
    left: bool,
}

pub(crate) struct Tablets {
    _seat: ZwpTabletSeatV2,
    tools: HashMap<ObjectId, Tool>,
    stroke: Stroke,
    pub(crate) near: Option<(WpCursorShapeDeviceV1, u32)>,
}

impl Tablets {
    pub(crate) fn new(
        manager: &ZwpTabletManagerV2,
        seat: &WlSeat,
        qh: &QueueHandle<State>,
    ) -> Self {
        Self {
            _seat: manager.get_tablet_seat(seat, qh, ()),
            tools: HashMap::new(),
            stroke: Stroke::default(),
            near: None,
        }
    }
}

impl Dispatch<ZwpTabletSeatV2, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwpTabletSeatV2,
        event: zwp_tablet_seat_v2::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let zwp_tablet_seat_v2::Event::ToolAdded { id } = event
            && let Some(tablets) = &mut state.tablets
        {
            let cursor = state.cursor_shapes.get_tablet_tool_v2(&id, qh, ());
            tablets.tools.insert(
                id.id(),
                Tool {
                    eraser: false,
                    cursor,
                },
            );
        }
    }

    event_created_child!(State, ZwpTabletSeatV2, [
        zwp_tablet_seat_v2::EVT_TABLET_ADDED_OPCODE => (ZwpTabletV2, ()),
        zwp_tablet_seat_v2::EVT_TOOL_ADDED_OPCODE => (ZwpTabletToolV2, ()),
        zwp_tablet_seat_v2::EVT_PAD_ADDED_OPCODE => (ZwpTabletPadV2, ()),
    ]);
}

impl Dispatch<ZwpTabletToolV2, ()> for State {
    fn event(
        state: &mut Self,
        tool: &ZwpTabletToolV2,
        event: zwp_tablet_tool_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(tablets) = &mut state.tablets else {
            return;
        };
        let stroke = &mut tablets.stroke;
        match event {
            zwp_tablet_tool_v2::Event::Type { tool_type } => {
                if let Some(known) = tablets.tools.get_mut(&tool.id()) {
                    known.eraser = tool_type == WEnum::Value(zwp_tablet_tool_v2::Type::Eraser);
                }
            }
            zwp_tablet_tool_v2::Event::ProximityIn {
                serial, surface, ..
            } => {
                stroke.surface = state.surface_ids.get(&surface.id()).copied();
                tablets.near = tablets
                    .tools
                    .get(&tool.id())
                    .map(|known| (known.cursor.clone(), serial));
            }
            zwp_tablet_tool_v2::Event::ProximityOut => stroke.left = true,
            zwp_tablet_tool_v2::Event::Down { serial } => {
                state.last_serial = serial;
                stroke.touching = Some(true);
            }
            zwp_tablet_tool_v2::Event::Up => stroke.touching = Some(false),
            zwp_tablet_tool_v2::Event::Motion { x, y } => stroke.at = Some((x as f32, y as f32)),
            zwp_tablet_tool_v2::Event::Pressure { pressure } => {
                stroke.pressure = pressure as f32 / FULL_PRESSURE;
            }
            zwp_tablet_tool_v2::Event::Removed => {
                if let Some(removed) = tablets.tools.remove(&tool.id()) {
                    if tablets
                        .near
                        .as_ref()
                        .is_some_and(|(cursor, _)| *cursor == removed.cursor)
                    {
                        tablets.near = None;
                    }
                    removed.cursor.destroy();
                }
                tool.destroy();
            }
            zwp_tablet_tool_v2::Event::Frame { .. } => {
                let eraser = tablets
                    .tools
                    .get(&tool.id())
                    .is_some_and(|known| known.eraser);
                let stroke = std::mem::take(&mut tablets.stroke);
                if let Some(surface) = stroke.surface {
                    state.pointer_surface = surface;
                }
                let surface = state.pointer_surface;
                state.input.push(InputEvent::Pen(Some(Pen {
                    pressure: stroke.pressure,
                    eraser,
                })));
                if let Some((x, y)) = stroke.at {
                    state.input.push(InputEvent::PointerMoved { surface, x, y });
                }
                if let Some(pressed) = stroke.touching {
                    state.input.push(InputEvent::PointerButton {
                        button: PointerButton::Primary,
                        pressed,
                    });
                }
                tablets.stroke.pressure = stroke.pressure;
                if stroke.left {
                    tablets.near = None;
                    state.input.push(InputEvent::PointerLeft);
                    state.input.push(InputEvent::Pen(None));
                }
                state.apply_cursor();
            }
            _ => {}
        }
    }
}

impl Dispatch<ZwpTabletPadV2, ()> for State {
    fn event(
        _: &mut Self,
        pad: &ZwpTabletPadV2,
        event: zwp_tablet_pad_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_tablet_pad_v2::Event::Removed = event {
            pad.destroy();
        }
    }

    event_created_child!(State, ZwpTabletPadV2, [
        zwp_tablet_pad_v2::EVT_GROUP_OPCODE => (ZwpTabletPadGroupV2, ()),
    ]);
}

impl Dispatch<ZwpTabletPadGroupV2, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwpTabletPadGroupV2,
        _: zwp_tablet_pad_group_v2::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }

    event_created_child!(State, ZwpTabletPadGroupV2, [
        zwp_tablet_pad_group_v2::EVT_RING_OPCODE => (ZwpTabletPadRingV2, ()),
        zwp_tablet_pad_group_v2::EVT_STRIP_OPCODE => (ZwpTabletPadStripV2, ()),
    ]);
}

delegate_noop!(State: ignore ZwpTabletV2);
delegate_noop!(State: ignore ZwpTabletPadRingV2);
delegate_noop!(State: ignore ZwpTabletPadStripV2);
delegate_noop!(State: ZwpTabletManagerV2);
