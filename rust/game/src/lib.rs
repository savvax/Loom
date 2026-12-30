#![forbid(unsafe_code)]

mod atlas;
mod bucket_queue;
mod camera;
mod clock;
mod grid_path;
mod mesh;
mod nav;
mod number;
mod pixels;
mod platformer;
mod rows;
mod sprites;
mod tiles;

pub use atlas::Frame;
pub use camera::CameraRig;
pub use clock::{FixedClock, MAX_FRAME_SECONDS, MAX_TIME_SCALE, SUBTICKS};
pub use grid_path::{BLOCKED, GridPathfinder, MAX_CELLS, line_is_clear};
pub use mesh::{MAX_POLYGON_POINTS, MAX_POLYGONS, NavMesh};
pub use nav::{COORDINATE_LIMIT, NavGrid, NavPath, NavShape, NavShapeKind, SIZE_LIMIT};
pub use pixels::{MAX_ART_COLORS, MAX_ART_SIDE, PixelArt};
pub use platformer::{CastHit, PlatformerInput, PlatformerMode, PlatformerState, PlatformerTuning, PlatformerWorld};
pub use sprites::{
    MAX_CLIPS, MAX_EVENTS_PER_CLIP, MAX_FRAMES_PER_CLIP, MAX_HOLD, MIN_HOLD, SpriteAnimator, SpriteClip, SpriteEvent,
    SpriteSheet,
};
pub use tiles::{
    Ascii, CodeTable, Colliders, Collision, FLIP_DIAGONAL, FLIP_HORIZONTAL, FLIP_VERTICAL, GID_MASK, MAX_LAYERS,
    MAX_OBJECTS, MAX_SIDE, MAX_TILESETS, MapObject, Polygons, TileInfo, TileLayer, TileRect, Tilemap, Tileset, Trigger,
    ascii, decode_gids, encode_gids,
};

pub type Cell = [i32; 2];
pub type Point = [f32; 2];
pub type Point3 = [f32; 3];
