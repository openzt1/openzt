//! Offsets and bits of the `0x8c`-byte `BFTile`. `+0x00` is the unit list's sentinel.

/// The size of a tile; the map keeps them in one array.
pub(crate) const TILE_SIZE: u32 = 0x8c;
/// Four occupant slots, two rows of two.
pub(crate) const TILE_OCCUPANTS: u32 = 0x04;
/// The last occupant slot, which a building footprint tile keeps its building in.
pub(crate) const TILE_BUILDING_SLOT: u32 = 0x10;
/// One fence per even direction (N, E, S, W).
pub(crate) const TILE_FENCES: u32 = 0x14;
/// The `[x0, y0, x1, y1]` screen rectangle the tile's contents cover.
pub(crate) const TILE_SCREEN_RECT: u32 = 0x24;
/// The `[x, y]` map position.
pub(crate) const TILE_POSITION: u32 = 0x34;
/// The elevation of corner `7`.
pub(crate) const TILE_HEIGHT: u32 = 0x3c;
pub(crate) const TILE_VIRTUAL_POSITION: u32 = 0x40;
pub(crate) const TILE_SAVED_PATH: u32 = 0x4c;
/// The terrain image, which starts with its layer `vector`.
pub(crate) const TILE_TERRAIN_IMAGE: u32 = 0x50;
/// The terrain image's rectangle.
pub(crate) const TILE_IMAGE_RECT: u32 = 0x6c;
pub(crate) const TILE_IMAGE_STATE: u32 = 0x7c;
pub(crate) const TILE_TERRAIN_TYPE: u32 = 0x80;
/// Two bits of rise per corner.
pub(crate) const TILE_SLOPE: u32 = 0x81;
/// Two bits per even direction, at the direction's bit position: the drop across that edge of the tile.
pub(crate) const TILE_EDGE_FLAGS: u32 = 0x82;
/// The [`TILE_WATER_BITS`], [`TILE_PATH_BIT`] and [`TILE_IN_ZOO_BIT`].
pub(crate) const TILE_TERRAIN_FLAGS: u32 = 0x83;
/// A bit per moved corner `1`, `3`, `5` and `7`.
pub(crate) const TILE_CORNER_FLAGS: u32 = 0x84;
/// The [`TILE_REDRAW_BIT`], [`TILE_TERRAIN_CHANGED_BIT`] and [`TILE_TANK_BIT`].
pub(crate) const TILE_FLAGS: u32 = 0x85;
/// Non-zero on a tile whose shape may change.
pub(crate) const TILE_SHAPE_CHANGEABLE: u32 = 0x86;
pub(crate) const TILE_PAINTABLE: u32 = 0x87;
/// The tile list of the habitat owning the tile.
pub(crate) const TILE_OWNER: u32 = 0x88;

pub(crate) const TILE_WATER_BITS: u8 = 0x3;
/// The bits of [`TILE_TERRAIN_FLAGS`] painting sets from the water depth: water and, at bit `2`, deep water.
pub(crate) const TILE_DEPTH_BITS: u8 = 0x7;
pub(crate) const TILE_PATH_BIT: u8 = 0x8;
pub(crate) const TILE_IN_ZOO_BIT: u8 = 0x40;
pub(crate) const TILE_REDRAW_BIT: u8 = 0x1;
pub(crate) const TILE_TERRAIN_CHANGED_BIT: u8 = 0x2;
pub(crate) const TILE_TANK_BIT: u8 = 0x20;
