use adler_render::Renderer;
use adler_scene::{Node, Scene};
use adler_text::{GlyphAtlas, TextSystem};
use adler_wayland::{InputEvent, Key, PointerButton, Window, WindowOptions};

use crate::Error;

const ATLAS_SIZE: u32 = 2048;

pub enum Event {
    Click(Node),
    Key(Key),
}

pub struct AppOptions {
    pub title: String,
    pub app_id: String,
    pub width: u32,
    pub height: u32,
}

pub struct App {
    window: Window,
    renderer: Renderer,
    scene: Scene,
    text: TextSystem,
    atlas: GlyphAtlas,
}

impl App {
    pub fn new(options: AppOptions, scene: Scene) -> Result<Self, Error> {
        let window = Window::open(WindowOptions {
            title: options.title,
            app_id: options.app_id,
            width: options.width,
            height: options.height,
        })?;
        let renderer = Renderer::new(
            window.display_ptr(),
            window.surface_ptr(),
            window.physical_size(),
            ATLAS_SIZE,
        )?;
        Ok(Self {
            window,
            renderer,
            scene,
            text: TextSystem::default(),
            atlas: GlyphAtlas::new(ATLAS_SIZE),
        })
    }

    pub fn run(mut self, mut handle: impl FnMut(&mut Scene, Event)) -> Result<(), Error> {
        let mut frame_pending = false;
        let mut needs_redraw = true;
        loop {
            let changes = self.window.wait()?;
            if changes.close {
                return Ok(());
            }
            if changes.frame {
                frame_pending = false;
            }
            if changes.resized {
                self.renderer.resize(self.window.physical_size());
                needs_redraw = true;
            }
            for input in changes.input {
                if let Some(event) = self.input(input) {
                    handle(&mut self.scene, event);
                }
            }
            needs_redraw |= self.scene.take_changed();
            if needs_redraw && !frame_pending {
                self.draw()?;
                needs_redraw = false;
                frame_pending = true;
            }
        }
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
            InputEvent::PointerButton { .. }
            | InputEvent::Scroll { .. }
            | InputEvent::KeyReleased(_) => {}
        }
        None
    }

    fn draw(&mut self) -> Result<(), Error> {
        let (width, height) = self.window.logical_size();
        self.scene
            .compute(width as f32, height as f32, &mut self.text);
        let list = self.scene.paint(self.window.scale(), &mut self.atlas);
        self.window.before_present();
        self.renderer.render(&list, &mut self.atlas, [0.0; 4])
    }
}
