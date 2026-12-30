mod ascii;
mod bits;
mod colliders;
mod gids;
mod table;

use crate::{
    MAX_CELLS, Point,
    atlas::{self, Frame},
};
use bits::WORD;
use std::collections::BTreeMap;

pub use ascii::{Ascii, ascii};
pub use colliders::{Colliders, Polygons, Trigger};
pub use gids::{decode_gids, encode_gids};
pub use table::CodeTable;

pub const FLIP_HORIZONTAL: u32 = 0x8000_0000;
pub const FLIP_VERTICAL: u32 = 0x4000_0000;
pub const FLIP_DIAGONAL: u32 = 0x2000_0000;
pub const GID_MASK: u32 = 0x0FFF_FFFF;
pub const MAX_SIDE: usize = 4096;
pub const MAX_LAYERS: usize = 16;
pub const MAX_TILESETS: usize = 32;
pub const MAX_OBJECTS: usize = 4096;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Collision {
    #[default]
    None,
    Solid,
    OneWay,
    SlopeRight,
    SlopeLeft,
    Custom,
}

impl Collision {
    const fn code(self) -> u8 {
        let strength = match self {
            Self::None => 0,
            Self::OneWay => 1,
            Self::Custom => 2,
            Self::SlopeRight | Self::SlopeLeft => 3,
            Self::Solid => 4,
        };
        strength << 4 | self as u8
    }

    fn turned(self, gid: u32) -> Self {
        let corner = match self {
            Self::SlopeRight => [0.0, 0.0],
            Self::SlopeLeft => [1.0, 0.0],
            other => return other,
        };
        if flipped(corner, gid)[0] < 0.5 { Self::SlopeRight } else { Self::SlopeLeft }
    }
}

const STRENGTH: u8 = 0xF0;

fn blocks(code: u8) -> bool {
    code & STRENGTH >= Collision::Custom.code() & STRENGTH
}

fn flipped([x, y]: Point, gid: u32) -> Point {
    let [x, y] = if gid & FLIP_DIAGONAL != 0 { [y, x] } else { [x, y] };
    [if gid & FLIP_HORIZONTAL != 0 { 1.0 - x } else { x }, if gid & FLIP_VERTICAL != 0 { 1.0 - y } else { y }]
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TileInfo {
    pub collision: Collision,
    pub shapes: Vec<Vec<Point>>,
    pub trigger: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tileset {
    pub first_gid: u32,
    pub image: String,
    pub image_width: i64,
    pub image_height: i64,
    pub tile_width: i64,
    pub tile_height: i64,
    pub columns: i64,
    pub tile_count: i64,
    pub margin: i64,
    pub spacing: i64,
    pub tiles: BTreeMap<u32, TileInfo>,
}

impl Default for Tileset {
    fn default() -> Self {
        Self {
            first_gid: 1,
            image: String::new(),
            image_width: 0,
            image_height: 0,
            tile_width: 0,
            tile_height: 0,
            columns: 0,
            tile_count: 0,
            margin: 0,
            spacing: 0,
            tiles: BTreeMap::new(),
        }
    }
}

impl Tileset {
    pub fn source_rect(&self, local: u32) -> Frame {
        if !self.contains(local) {
            return Frame::default();
        }
        let size = [self.tile_width, self.tile_height];
        atlas::frame(local.into(), self.columns.max(1), size, self.margin, self.spacing).unwrap_or_default()
    }

    fn contains(&self, local: u32) -> bool {
        self.tile_count <= 0 || i64::from(local) < self.tile_count
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TileLayer {
    pub name: String,
    pub width: i64,
    pub height: i64,
    pub gids: Vec<u32>,
    pub visible: bool,
    pub opacity: f32,
    pub collides: bool,
    pub offset: Point,
    pub parallax: Point,
}

impl Default for TileLayer {
    fn default() -> Self {
        Self {
            name: String::new(),
            width: 0,
            height: 0,
            gids: Vec::new(),
            visible: true,
            opacity: 1.0,
            collides: true,
            offset: [0.0; 2],
            parallax: [1.0; 2],
        }
    }
}

impl TileLayer {
    pub fn gid(&self, x: i64, y: i64) -> u32 {
        self.cell(x, y).map_or(0, |cell| self.gids[cell])
    }

    pub fn has_valid_extent(&self) -> bool {
        cell_count(self.width, self.height) == Some(self.gids.len())
    }

    fn cell(&self, x: i64, y: i64) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        let cell = usize::try_from(y.checked_mul(self.width)?.checked_add(x)?).ok()?;
        (cell < self.gids.len()).then_some(cell)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapObject {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub properties: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TileRect {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tilemap {
    pub width: i64,
    pub height: i64,
    pub tile_width: i64,
    pub tile_height: i64,
    pub tilesets: Vec<Tileset>,
    pub layers: Vec<TileLayer>,
    pub objects: Vec<MapObject>,
}

fn cell_count(width: i64, height: i64) -> Option<usize> {
    let side = |length: i64| usize::try_from(length).ok().filter(|side| (1..=MAX_SIDE).contains(side));
    let count = side(width)? * side(height)?;
    (count <= MAX_CELLS).then_some(count)
}

impl Tilemap {
    pub fn tileset(&self, gid: u32) -> Option<(usize, u32)> {
        let gid = gid & GID_MASK;
        if gid == 0 {
            return None;
        }
        let mut best: Option<(usize, &Tileset)> = None;
        for (index, tileset) in self.tilesets.iter().enumerate() {
            if tileset.first_gid <= gid && best.is_none_or(|(_, best)| tileset.first_gid > best.first_gid) {
                best = Some((index, tileset));
            }
        }
        let (index, tileset) = best?;
        let local = gid - tileset.first_gid;
        tileset.contains(local).then_some((index, local))
    }

    pub fn info(&self, gid: u32) -> Option<&TileInfo> {
        let (index, local) = self.tileset(gid)?;
        self.tilesets[index].tiles.get(&local)
    }

    pub fn collision(&self, x: i64, y: i64) -> Collision {
        let mut best = Collision::None;
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return best;
        }
        for layer in self.layers.iter().filter(|layer| layer.collides) {
            let gid = layer.gid(x, y);
            let Some(info) = self.info(gid) else { continue };
            if info.collision.code() & STRENGTH > best.code() & STRENGTH {
                best = info.collision.turned(gid);
            }
        }
        best
    }

    pub fn set_gid(&mut self, layer: usize, x: i64, y: i64, gid: u32) {
        if let Some(layer) = self.layers.get_mut(layer)
            && let Some(cell) = layer.cell(x, y)
        {
            layer.gids[cell] = gid;
        }
    }

    pub fn cell_blocks_path(&self, x: i64, y: i64) -> bool {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return false;
        }
        self.layers.iter().any(|layer| {
            let blocked = || self.info(layer.gid(x, y)).is_some_and(|info| blocks(info.collision.code()));
            layer.collides && layer.has_valid_extent() && blocked()
        })
    }

    pub fn blocked_grid(&self) -> Vec<u8> {
        let Some(count) = self.cells_within_limits() else { return Vec::new() };
        let mut grid = vec![0; count];
        let table = CodeTable::new(self, count);
        if table.is_empty() {
            return grid;
        }
        let width = self.width as usize;
        for layer in self.layers.iter().filter(|layer| layer.collides && layer.has_valid_extent()) {
            for (row, gids) in grid.chunks_exact_mut(width).zip(layer.gids.chunks_exact(layer.width as usize)) {
                for (cells, gids) in row.chunks_mut(WORD).zip(gids[..gids.len().min(width)].chunks(WORD)) {
                    let mut codes = [0; WORD];
                    if table.gather(&mut codes[..gids.len()], gids) as u8 >= Collision::Custom.code() & STRENGTH {
                        cells.iter_mut().zip(&codes).for_each(|(cell, &code)| *cell |= u8::from(blocks(code as u8)));
                    }
                }
            }
        }
        grid
    }

    fn cells_within_limits(&self) -> Option<usize> {
        let fits = self.layers.len() <= MAX_LAYERS && self.tilesets.len() <= MAX_TILESETS;
        cell_count(self.width, self.height).filter(|_| fits)
    }
}
