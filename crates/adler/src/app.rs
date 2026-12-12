use adler_render::{NewTarget, Presentation, Renderer};
use adler_scene::{Node, Scene};
use adler_text::{GlyphAtlas, TextSystem};
use adler_wayland::{
    Dmabuf, GlassArea, GlassMaterial, InputEvent, Key, PointerButton, Role, Wake, Window,
    WindowOptions,
};

use crate::Error;

const ATLAS_SIZE: u32 = 2048;

pub enum Event {
    Click(Node),
    Key(Key),
    KeyReleased(Key),
    Toplevels,
    Scroll(f32),
    Ready(usize),
    Due,
}

pub struct AppOptions {
    pub role: Role,
    pub width: u32,
    pub height: u32,
    pub list_toplevels: bool,
}

pub struct App {
    window: Window,
    renderer: Renderer,
    scene: Scene,
    text: TextSystem,
    atlas: GlyphAtlas,
    frame_pending: bool,
    needs_redraw: bool,
}

impl App {
    pub fn new(options: AppOptions, scene: Scene) -> Result<Self, Error> {
        let window = Window::open(WindowOptions {
            role: options.role,
            width: options.width,
            height: options.height,
            list_toplevels: options.list_toplevels,
        })?;
        let renderer = Renderer::new(
            window.main_device(),
            window.preferred_formats(),
            window.physical_size(),
            ATLAS_SIZE,
        )?;
        Ok(Self {
            window,
            renderer,
            scene,
            text: TextSystem::default(),
            atlas: GlyphAtlas::new(ATLAS_SIZE),
            frame_pending: false,
            needs_redraw: true,
        })
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    pub fn scene(&mut self) -> &mut Scene {
        &mut self.scene
    }

    pub fn wait(&mut self, wake: Wake<'_>) -> Result<Option<Vec<Event>>, Error> {
        let changes = self.window.wait(wake)?;
        if changes.close {
            return Ok(None);
        }
        if changes.frame {
            self.frame_pending = false;
        }
        if changes.material {
            let tint = self.window.glass_material() == GlassMaterial::Luca;
            self.scene.set_glass_tint(tint);
        }
        if changes.resized {
            self.renderer.resize(self.window.physical_size())?;
            self.needs_redraw = true;
        }
        let mut events = Vec::new();
        if changes.toplevels {
            events.push(Event::Toplevels);
        }
        events.extend(changes.ready.into_iter().map(Event::Ready));
        if changes.due {
            events.push(Event::Due);
        }
        for input in changes.input {
            events.extend(self.input(input));
        }
        Ok(Some(events))
    }

    pub fn present(&mut self) -> Result<(), Error> {
        self.needs_redraw |= self.scene.take_changed();
        if self.needs_redraw && !self.frame_pending {
            self.frame_pending = self.draw()?;
            self.needs_redraw = self.scene.animating();
            if self.needs_redraw && !self.frame_pending {
                self.window.request_frame();
                self.frame_pending = true;
            }
        }
        Ok(())
    }

    pub fn run(mut self, mut handle: impl FnMut(&mut Scene, &Window, Event)) -> Result<(), Error> {
        while let Some(events) = self.wait(Wake::default())? {
            for event in events {
                handle(&mut self.scene, &self.window, event);
            }
            self.present()?;
        }
        Ok(())
    }

    fn input(&mut self, input: InputEvent) -> Option<Event> {
        match input {
            InputEvent::PointerMoved { x, y } => self.scene.pointer_moved(x, y),
            InputEvent::PointerLeft => self.scene.pointer_left(),
            InputEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
            } => {
                return self.scene.pointer_button(pressed).map(Event::Click);
            }
            InputEvent::KeyPressed(key) => return Some(Event::Key(key)),
            InputEvent::KeyReleased(key) => return Some(Event::KeyReleased(key)),
            InputEvent::Scroll { dy, .. } => return Some(Event::Scroll(dy)),
            InputEvent::PointerButton { .. } => {}
        }
        None
    }

    fn draw(&mut self) -> Result<bool, Error> {
        let (width, height) = self.window.logical_size();
        self.scene
            .compute(width as f32, height as f32, &mut self.text);
        let list = self.scene.paint(self.window.scale(), &mut self.atlas);
        let glass: Vec<GlassArea> = list
            .glass
            .iter()
            .map(|area| GlassArea {
                rect: area.rect,
                radius: area.radius,
            })
            .collect();
        self.window.set_glass(&glass);
        let presentation = self.renderer.render(&list, &mut self.atlas, [0.0; 4])?;
        for id in self.renderer.take_retired() {
            self.window.remove_buffer(id);
        }
        for target in self.renderer.take_new_targets() {
            share(&mut self.window, target);
        }
        let Some(Presentation {
            target,
            acquire,
            release,
            damage,
        }) = presentation
        else {
            return Ok(false);
        };
        let damage: Vec<[i32; 4]> = damage
            .iter()
            .map(|region| {
                [
                    region.x0,
                    region.y0,
                    region.width() as i32,
                    region.height() as i32,
                ]
            })
            .collect();
        self.window.present(target, acquire, release, &damage);
        Ok(true)
    }
}

fn share(window: &mut Window, target: NewTarget) {
    let image = Dmabuf {
        size: target.size,
        fourcc: target.fourcc,
        modifier: target.modifier,
        planes: target
            .planes
            .iter()
            .map(|plane| (plane.offset, plane.stride))
            .collect(),
        fd: target.memory,
    };
    window.add_buffer(target.id, image, target.timeline);
}
