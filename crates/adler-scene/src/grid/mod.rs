//! Text in cells that comes straight from the program, for terminals. Only rows that changed are
//! shaped, and only they are drawn again.

mod paint;
mod pictures;
mod row;

use adler_text::{CellFont, CellLook, CellMetrics, Decoration, GlyphAtlas, TextSystem};
use taffy::NodeId;

use crate::{Node, Region, Scene};
pub(crate) use paint::Placed;
pub use pictures::{GridLayer, GridPicture};
use row::Row;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridLine {
    Straight,
    Double,
    Other(Decoration),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridCell {
    /// How many bytes of the row's text are in this cell.
    pub bytes: u8,
    /// How many cells the character takes up. Zero for one the character before it reaches into.
    pub cells: u8,
    pub look: CellLook,
    pub color: [u8; 3],
    pub background: Option<[u8; 3]>,
    pub underline: Option<(GridLine, [u8; 3])>,
    pub strikethrough: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridRow {
    pub text: String,
    pub cells: Vec<GridCell>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridCursorShape {
    Block,
    Bar,
    Underline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridCursor {
    pub column: u16,
    pub row: u16,
    pub cells: u8,
    pub shape: GridCursorShape,
    pub color: [u8; 3],
    /// The colour of a character under a block.
    pub text: [u8; 3],
}

/// What changed in a grid since the last time. One without rows is gone.
#[derive(Clone, Debug)]
pub struct GridUpdate {
    pub grid: u32,
    pub rows: u16,
    pub changed: Vec<(u16, GridRow)>,
    pub cursor: Option<GridCursor>,
    /// The pictures in it, if they aren't the ones from last time.
    pub pictures: Option<Vec<GridPicture>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridCaret {
    #[default]
    Solid,
    Hollow,
    Hidden,
}

/// Where a grid is shown, and in which font.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridView {
    pub grid: u32,
    pub family: Option<&'static str>,
    pub size: f32,
    pub line_height: f32,
    pub caret: GridCaret,
}

/// How many cells there is room for, and the size of one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridFit {
    pub columns: u32,
    pub rows: u32,
    pub cell: [f32; 2],
    /// How many pixels of the screen a pixel of the interface is.
    pub scale: f32,
}

#[derive(Default)]
pub(crate) struct Grid {
    font: Option<(CellFont, FontChoice)>,
    rows: Vec<Row>,
    pictures: Vec<GridPicture>,
    cursor: Option<GridCursor>,
    caret: GridCaret,
    damage: Vec<Region>,
}

#[derive(Clone, Copy, PartialEq)]
struct FontChoice {
    family: Option<&'static str>,
    size: f32,
    line_height: f32,
}

impl Grid {
    fn metrics(&self) -> Option<CellMetrics> {
        self.font.as_ref().map(|(font, _)| font.metrics())
    }

    fn damage_row(&mut self, row: usize) {
        if let Some(metrics) = self.metrics() {
            let top = row as i32 * metrics.height as i32;
            let bottom = top + metrics.height as i32;
            self.damage.push(Region::new(0, top, i32::MAX, bottom));
        }
    }

    fn damage_cursor(&mut self) {
        if let (Some(cursor), Some(metrics)) = (self.cursor, self.metrics()) {
            let left = i32::from(cursor.column) * metrics.width as i32;
            let top = i32::from(cursor.row) * metrics.height as i32;
            self.damage.push(Region::new(
                left,
                top,
                left + i32::from(cursor.cells) * metrics.width as i32,
                top + metrics.height as i32,
            ));
        }
    }

    fn update(&mut self, update: GridUpdate) {
        for gone in usize::from(update.rows)..self.rows.len() {
            self.damage_row(gone);
        }
        self.rows.resize_with(update.rows.into(), Row::default);
        for (index, content) in update.changed {
            let index = usize::from(index);
            if let Some(row) = self.rows.get_mut(index)
                && row.set(content)
            {
                self.damage_row(index);
            }
        }
        if let Some(pictures) = update.pictures {
            self.set_pictures(pictures);
        }
        if self.cursor != update.cursor {
            self.damage_cursor();
            self.cursor = update.cursor;
            self.damage_cursor();
        }
    }

    fn show(&mut self, view: &GridView, scale: f32, system: &mut TextSystem) -> CellMetrics {
        let choice = FontChoice {
            family: view.family,
            size: view.size,
            line_height: view.line_height,
        };
        let fits =
            |(font, chosen): &(CellFont, FontChoice)| *chosen == choice && font.fits(system, scale);
        if !self.font.as_ref().is_some_and(fits) {
            let font = CellFont::new(
                system,
                choice.family,
                choice.size,
                choice.line_height,
                scale,
            );
            self.font = Some((font, choice));
            for row in &mut self.rows {
                row.forget();
            }
            self.damage.push(Region::EVERYWHERE);
        }
        if self.caret != view.caret {
            self.caret = view.caret;
            self.damage_cursor();
        }
        let (font, _) = self.font.as_mut().expect("the font was just chosen");
        for row in &mut self.rows {
            row.shape(font, system);
        }
        font.metrics()
    }

    fn prepare(&mut self, atlas: &mut GlyphAtlas) {
        if let Some((font, _)) = &mut self.font {
            for (index, row) in self.rows.iter_mut().enumerate() {
                row.place(index, font, atlas);
            }
        }
    }
}

impl Scene {
    pub fn set_grid(&mut self, node: Node, view: GridView) {
        let data = self.data_mut(node);
        if data.grid.replace(view) == Some(view) {
            return;
        }
        if !self.grid_nodes.contains(&node.0) {
            self.grid_nodes.push(node.0);
        }
        self.touch(node.0);
    }

    pub fn update_grid(&mut self, update: GridUpdate) {
        let source = update.grid;
        if update.rows == 0 {
            self.grids.remove(&source);
        } else {
            self.grids.entry(source).or_default().update(update);
        }
        for index in 0..self.grid_nodes.len() {
            let id = self.grid_nodes[index];
            if self.grid_view(id).is_some_and(|view| view.grid == source) {
                self.touch(id);
            }
        }
    }

    fn grid_view(&self, id: NodeId) -> Option<GridView> {
        self.tree.get_node_context(id)?.grid
    }

    fn grids_in(&self, root: NodeId) -> Vec<(NodeId, GridView)> {
        self.grid_nodes
            .iter()
            .filter(|&&id| self.top(id) == root)
            .filter_map(|&id| Some((id, self.grid_view(id)?)))
            .collect()
    }

    /// Shapes what changed in the grids of a surface, once it has been laid out.
    pub fn shape_grids(&mut self, root: Node, scale: f32, system: &mut TextSystem) {
        for (id, view) in self.grids_in(root.0) {
            let grid = self.grids.entry(view.grid).or_default();
            let metrics = grid.show(&view, scale, system);
            let size = self.tree.layout(id).expect("the grid is laid out").size;
            let cell = [metrics.width, metrics.height].map(|side| side as f32 / scale);
            let fit = GridFit {
                columns: (size.width / cell[0] + 0.01) as u32,
                rows: (size.height / cell[1] + 0.01) as u32,
                cell,
                scale,
            };
            if fit.columns > 0 && fit.rows > 0 && self.grid_fits.insert(id, fit) != Some(fit) {
                self.new_grid_fits.push((Node(id), fit));
            }
        }
    }

    /// Where text typed into a view shows up, which in a grid is the cell its cursor is in
    /// and in a drawing where it says.
    pub fn caret_rect(&self, node: Node) -> Option<[f32; 4]> {
        let rect = self.visible_rect(node)?;
        let cell = || {
            let grid = self.grids.get(&self.grid_view(node.0)?.grid)?;
            let [width, height] = self.grid_fits.get(&node.0)?.cell;
            let cursor = grid.cursor?;
            Some([
                rect[0] + f32::from(cursor.column) * width,
                rect[1] + f32::from(cursor.row) * height,
                f32::from(cursor.cells) * width,
                height,
            ])
        };
        let drawn = || {
            let [x, y, width, height] = self.drawn_caret(node.0)?;
            Some([rect[0] + x, rect[1] + y, width, height])
        };
        Some(cell().or_else(drawn).unwrap_or(rect))
    }

    /// The grids whose room changed since the last call.
    pub fn take_grid_fits(&mut self) -> Vec<(Node, GridFit)> {
        std::mem::take(&mut self.new_grid_fits)
    }

    pub(crate) fn prepare_grids(&mut self, root: NodeId, atlas: &mut GlyphAtlas) {
        for (_, view) in self.grids_in(root) {
            if let Some(grid) = self.grids.get_mut(&view.grid) {
                grid.prepare(atlas);
            }
        }
    }

    pub(crate) fn settle_grids(&mut self, root: NodeId) {
        for (_, view) in self.grids_in(root) {
            if let Some(grid) = self.grids.get_mut(&view.grid) {
                grid.damage.clear();
            }
        }
    }
}
