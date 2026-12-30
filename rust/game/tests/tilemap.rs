use loom_game::{
    CodeTable, Colliders, Collision, FLIP_DIAGONAL, FLIP_HORIZONTAL, FLIP_VERTICAL, Frame, GID_MASK, MAX_CELLS,
    MAX_LAYERS, MAX_SIDE, Point, TileInfo, TileLayer, TileRect, Tilemap, Tileset, ascii, decode_gids, encode_gids,
};
use std::collections::BTreeMap;

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % limit as u64) as usize
    }

    fn extreme(&mut self) -> i64 {
        let ends = [0, -1, 1, 4096, 4097, 1 << 20, i32::MAX.into(), i32::MIN.into(), i64::MAX, i64::MIN, i64::MAX / 2];
        if self.below(10) < 6 { self.below(221) as i64 - 20 } else { ends[self.below(ends.len())] }
    }

    fn gid(&mut self) -> u32 {
        match self.below(6) {
            0 => 0,
            1 => (self.below(1 << 16) << 16 | self.below(1 << 16)) as u32,
            _ => (1 + self.below(40)) as u32 | (self.below(8) as u32) << 29,
        }
    }
}

fn tile(collision: Collision) -> TileInfo {
    TileInfo { collision, ..TileInfo::default() }
}

fn named(collision: Collision, trigger: &str) -> TileInfo {
    TileInfo { trigger: Some(trigger.into()), ..tile(collision) }
}

fn custom(shapes: &[&[Point]]) -> TileInfo {
    TileInfo { shapes: shapes.iter().map(|shape| shape.to_vec()).collect(), ..tile(Collision::Custom) }
}

fn tileset(first_gid: u32, tile_count: i64, tiles: &[(u32, TileInfo)]) -> Tileset {
    let tiles = tiles.iter().cloned().collect();
    Tileset { first_gid, tile_width: 8, tile_height: 8, columns: 4, tile_count, tiles, ..Tileset::default() }
}

fn layer(width: i64, height: i64, gids: &[u32]) -> TileLayer {
    TileLayer { width, height, gids: gids.to_vec(), ..TileLayer::default() }
}

fn hidden(layer: TileLayer) -> TileLayer {
    TileLayer { collides: false, ..layer }
}

fn tilemap(width: i64, height: i64, tilesets: Vec<Tileset>, layers: Vec<TileLayer>) -> Tilemap {
    Tilemap { width, height, tile_width: 8, tile_height: 8, tilesets, layers, objects: Vec::new() }
}

fn whole(_: &str) -> Vec<&str> {
    panic!("rows of single bytes are not split")
}

fn drawn(rows: &[&str], legend: &[(&str, u32)], tiles: &[(u32, TileInfo)]) -> Tilemap {
    let grid = ascii(rows, legend, whole).unwrap();
    let (width, height) = (grid.width as i64, grid.height as i64);
    tilemap(width, height, vec![tileset(1, 64, tiles)], vec![layer(width, height, &grid.gids)])
}

fn rect(x: i64, y: i64, width: i64, height: i64) -> TileRect {
    TileRect { x, y, width, height }
}

fn triggers(found: &Colliders) -> Vec<(&str, TileRect)> {
    found.triggers.iter().map(|trigger| (&*trigger.name, trigger.rect)).collect()
}

fn polygons(found: &Colliders) -> Vec<&[Point]> {
    found.polygons.iter().collect()
}

fn area(points: &[Point]) -> f32 {
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f32>() / 2.0
}

#[test]
fn rows_of_text_become_gids() {
    let grid = ascii(&["#.#", "##", " =#."], &[("#", 1), ("=", 2)], whole).unwrap();
    assert_eq!((grid.width, grid.height), (4, 3));
    assert_eq!(grid.gids, [1, 0, 1, 0, 1, 1, 0, 0, 0, 2, 1, 0]);
    assert_eq!(ascii(&["."], &[(".", 7)], whole).unwrap().gids, [7]);
}

#[test]
fn the_legend_wins_over_blank_cells_and_takes_whole_characters() {
    fn characters(row: &str) -> Vec<&str> {
        let ends = row.char_indices().filter(|&(at, c)| at > 0 && c != '\n' && c != '\u{301}').map(|(at, _)| at);
        let mut start = 0;
        ends.chain([row.len()]).map(|end| &row[std::mem::replace(&mut start, end)..end]).collect()
    }
    let legend = [("K", u32::MAX), (" ", 17), (".", 9), ("\r\n", 3), ("é", 5)];
    assert_eq!(ascii(&["K.", " "], &legend, whole).unwrap().gids, [u32::MAX, 9, 17, 0]);
    assert_eq!(ascii(&["K\r\n", "e\u{301}."], &legend, characters).unwrap().gids, [u32::MAX, 3, 5, 9]);
    for rows in [["K.", " ?"], ["é.", " ?"]] {
        assert_eq!(ascii(&rows, &legend, characters).unwrap_err(), "unknown ascii tile '?' at 1,1");
    }
}

#[test]
fn text_with_unknown_tiles_or_over_the_limits_is_refused() {
    let refused = |rows: &[&str]| ascii(rows, &[("#", 1)], whole).unwrap_err();
    assert_eq!(refused(&["#?"]), "unknown ascii tile '?' at 1,0");
    assert_eq!(refused(&[]), "ascii map has no rows");
    assert_eq!(refused(&[""]), "ascii map is empty");
    assert_eq!(refused(&[&".".repeat(MAX_SIDE + 1)]), "ascii row has 4097 columns, limit 4096");
    assert_eq!(refused(&vec!["."; MAX_SIDE + 1]), "ascii map has 4097 rows, limit 4096");
    assert_eq!(refused(&vec![&*".".repeat(2048); 1024]), "ascii map has 2097152 cells, limit 1048576");
}

#[test]
fn a_cell_blocks_paths_exactly_where_the_grid_does_after_edits() {
    let kinds = [
        Collision::None,
        Collision::Solid,
        Collision::OneWay,
        Collision::SlopeRight,
        Collision::SlopeLeft,
        Collision::Custom,
    ];
    let mut first: Vec<_> = (0..8).map(|local| (local, tile(kinds[local as usize % 6]))).collect();
    first[6].1.trigger = Some("door".into());
    let second = [(0, tile(Collision::None)), (1, tile(Collision::Solid)), (2, tile(Collision::OneWay))];
    let third = [(2, tile(Collision::Custom)), (3, tile(Collision::SlopeLeft))];
    let tilesets = vec![tileset(1, 8, &first), tileset(6, 4, &second), tileset(50_000, 4, &third)];
    let choices = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 50_002, 50_003, 50_009, 0x8000_0002, 0x4000_0007, 0x2000_0005];
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let shapes = [(13, 9, true, 0), (7, 4, true, 0), (20, 12, true, 0), (13, 9, false, 0), (13, 9, true, 1)];
    let mut layers = Vec::new();
    for (width, height, collides, missing) in shapes {
        let gids: Vec<u32> = (missing..width * height).map(|_| choices[random.below(choices.len())]).collect();
        layers.push(TileLayer { collides, ..layer(width, height, &gids) });
    }
    let mut map = tilemap(13, 9, tilesets, layers);
    for _ in 0..40 {
        let grid = map.blocked_grid();
        assert_eq!(grid.len(), 13 * 9);
        for (cell, &blocked) in grid.iter().enumerate() {
            assert_eq!(map.cell_blocks_path(cell as i64 % 13, cell as i64 / 13), blocked != 0);
        }
        let blocked = grid.iter().filter(|&&blocked| blocked != 0).count();
        assert!(blocked > 0 && blocked < grid.len());
        for _ in 0..6 {
            let layer = random.below(shapes.len());
            let (x, y) = (random.below(shapes[layer].0 as usize), random.below(shapes[layer].1 as usize));
            map.set_gid(layer, x as i64, y as i64, choices[random.below(choices.len())]);
        }
    }
    assert!(!map.cell_blocks_path(-1, 0) && !map.cell_blocks_path(13, 0) && !map.cell_blocks_path(0, 9));
}

#[test]
fn gids_survive_their_text() {
    let flipped = 5 | FLIP_HORIZONTAL | FLIP_DIAGONAL;
    let mut gids = vec![0, 0, 1, flipped, flipped, u32::MAX, GID_MASK, 3];
    gids.resize(gids.len() + 300_000, 9 | FLIP_VERTICAL);
    gids.extend((0..1000).map(|value| value % 7));
    let text = encode_gids(&gids);
    assert!(text.len() < 5000);
    assert_eq!(decode_gids(&text, gids.len()), Some(gids));
    let full = vec![1; MAX_CELLS];
    assert_eq!(decode_gids(&encode_gids(&full), full.len()), Some(full));
    assert_eq!(encode_gids(&[]), "");
    assert_eq!(decode_gids("", 0), Some(Vec::new()));
}

#[test]
fn broken_texts_are_refused() {
    let gids = [1, 1, 2, 3, 3, 3];
    let text = encode_gids(&gids);
    assert_eq!(text, "AgEBAgMD");
    assert_eq!(decode_gids(&text, 6).as_deref(), Some(&gids[..]));
    assert_eq!(decode_gids("AQc=", 1), Some(vec![7]));
    let long = "A".repeat(1 << 20);
    let refused = [
        (&*text, 5),
        (&text, 7),
        (&text, MAX_CELLS + 1),
        (&text, usize::MAX),
        ("!!!not base64", 6),
        ("////////", 6),
        ("AAE=", 1),
        ("AQ==", 1),
        ("/////38B", 1),
        (&long, 1),
        ("AQ==", 0),
        ("AgEBAgM=", 6),
        ("AgEBAg", 6),
        ("AgEBAgM", 6),
        ("AgEBAgMDAA==", 6),
        ("AgEBAgMDAAA=", 6),
        (" AgEBAgMD", 6),
        ("AgEBAgMD\n", 6),
        ("AgEB\nAgMD", 6),
        ("AgEB\r\nAgMD", 6),
        ("AgEBAgMD====", 6),
        ("AgEBAg-_", 6),
        ("AgEB\0gMD", 6),
        ("AgEBAgM\u{e9}", 6),
        ("AQ", 1),
        ("AQc", 1),
        ("AQc==", 1),
        ("AQd=", 1),
        ("AY8=", 1),
        ("", 1),
        ("====", 1),
        (" ", 0),
    ];
    for (text, count) in refused {
        assert_eq!(decode_gids(text, count), None, "{count}");
    }
}

#[test]
fn runs_are_read_by_the_byte() {
    let max = u32::MAX;
    assert_eq!(decode_gids("Av////8P", 2), Some(vec![max, max]));
    assert_eq!(decode_gids("AQACDA==", 3), Some(vec![0, 12, 12]));
    assert_eq!(decode_gids("Af////8PAgABgAE=", 4), Some(vec![max, 0, 0, 128]));
    assert_eq!(decode_gids("AQcBgA==", 2), None);
    for text in ["", "AAE=", "AgE=", "AYA=", "AYCAgIAQ", "AQMBBA==", "AQAA"] {
        assert_eq!(decode_gids(text, 1), None, "{text}");
    }
    assert_eq!(decode_gids("AAA=", usize::MAX), None);
}

#[test]
fn short_payloads_keep_their_runs() {
    let texts = [
        "AgE=",
        "AgECAg==",
        "AgECAgID",
        "AgECAgIDAgQ=",
        "AgECAgIDAgQCBQ==",
        "AgECAgIDAgQCBQIG",
        "AgECAgIDAgQCBQIGAgc=",
        "AgECAgIDAgQCBQIGAgcCCA==",
        "AgECAgIDAgQCBQIGAgcCCAIJ",
        "AgECAgIDAgQCBQIGAgcCCAIJAgo=",
    ];
    for (text, runs) in texts.iter().zip(1..) {
        let gids: Vec<u32> = (1..=runs).flat_map(|gid| [gid, gid]).collect();
        assert_eq!(decode_gids(text, gids.len()), Some(gids), "{text}");
    }
}

#[test]
fn custom_shapes_follow_the_tile_size_inside_map_cells() {
    let shape = |size: [i64; 2], points: &[Point]| {
        let set = Tileset { tile_width: size[0], tile_height: size[1], ..tileset(1, 1, &[(0, custom(&[points]))]) };
        let map = Tilemap { tile_width: 16, tile_height: 16, ..tilemap(1, 1, vec![set], vec![layer(1, 1, &[1])]) };
        map.colliders().polygons.iter().next().unwrap().to_vec()
    };
    let lower_half: &[Point] = &[[0.0, 0.5], [1.0, 0.5], [1.0, 1.0], [0.0, 1.0]];
    assert_eq!(shape([16, 32], lower_half), [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
    let full: &[Point] = &[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    assert_eq!(shape([32, 16], full), [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]]);
    assert_eq!(shape([8, 8], full), [[0.0, 0.5], [0.5, 0.5], [0.5, 1.0], [0.0, 1.0]]);
}

#[test]
fn random_texts_give_the_asked_count_or_nothing() {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=";
    let mut random = Random(99);
    let mut read = 0;
    for _ in 0..100_000 {
        let mut text = String::new();
        for _ in 0..random.below(5) * 4 {
            text.push(letters[if random.below(2) == 0 { random.below(2) } else { random.below(65) }].into());
        }
        let count = random.below(24);
        if let Some(gids) = decode_gids(&text, count) {
            assert_eq!(gids.len(), count);
            read += 1;
        }
    }
    assert!(read > 100, "{read}");
}

#[test]
fn a_tile_knows_its_place_in_the_image() {
    let mut set = Tileset { tile_width: 16, tile_height: 16, margin: 1, spacing: 2, ..tileset(1, 16, &[]) };
    for (local, x, y) in [(0, 1, 1), (5, 19, 19), (15, 55, 55)] {
        assert_eq!(set.source_rect(local), Frame { x, y, width: 16, height: 16 });
    }
    assert_eq!(set.source_rect(16), Frame::default());
    set.tile_width = i64::MAX;
    assert_eq!(set.source_rect(0), Frame::default());
}

#[test]
fn the_strongest_collision_of_all_layers_wins() {
    let tiles = [
        (0, tile(Collision::OneWay)),
        (1, tile(Collision::Solid)),
        (2, tile(Collision::SlopeRight)),
        (3, custom(&[&[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]])),
    ];
    let first = layer(5, 1, &[1, 1, 4, 4, 0]);
    let second = layer(5, 1, &[2, 4, 3, 1, 3 | FLIP_HORIZONTAL]);
    let ghost = hidden(layer(5, 1, &[0, 0, 0, 0, 2]));
    let map = tilemap(5, 1, vec![tileset(1, 4, &tiles)], vec![first, second, ghost]);
    let found: Vec<Collision> = (-1..6).map(|x| map.collision(x, 0)).collect();
    use Collision::{Custom, None as Free, SlopeLeft, SlopeRight, Solid};
    assert_eq!(found, [Free, Solid, Custom, SlopeRight, Custom, SlopeLeft, Free]);
    assert_eq!(map.collision(0, 1), Free);
    assert_eq!((map.tileset(0), map.tileset(5)), (None, None));
    assert_eq!(map.tileset(4 | FLIP_VERTICAL), Some((0, 3)));
    assert_eq!(map.info(2 | FLIP_DIAGONAL).unwrap().collision, Solid);
}

#[test]
fn the_grid_blocks_all_but_one_way_tiles_and_triggers() {
    let tiles = [
        (0, tile(Collision::Solid)),
        (1, tile(Collision::OneWay)),
        (2, tile(Collision::SlopeLeft)),
        (3, tile(Collision::Custom)),
        (4, named(Collision::None, "t")),
    ];
    let mut map = drawn(&["#-\\c", "t..#"], &[("#", 1), ("-", 2), ("\\", 3), ("c", 4), ("t", 5)], &tiles);
    assert_eq!(map.blocked_grid(), [1, 0, 1, 1, 0, 0, 0, 1]);
    map.layers[0].collides = false;
    assert_eq!(map.blocked_grid(), [0; 8]);
}

#[test]
fn a_full_map_is_one_rectangle() {
    let side = 1024;
    let set = tileset(1, 1, &[(0, tile(Collision::Solid))]);
    let found = tilemap(side, side, vec![set], vec![layer(side, side, &vec![1; MAX_CELLS])]).colliders();
    assert_eq!(found.solids, [rect(0, 0, side, side)]);
    assert_eq!(found.tile_count, MAX_CELLS);
}

#[test]
fn solid_cells_join_to_rectangles() {
    let solid = [(0, tile(Collision::Solid))];
    let found = drawn(&["#....", "#....", "#####"], &[("#", 1)], &solid).colliders();
    assert_eq!(found.solids, [rect(0, 0, 1, 3), rect(1, 2, 4, 1)]);
    assert_eq!(found.tile_count, 7);
    let found = drawn(&["##.", "###", "##."], &[("#", 1)], &solid).colliders();
    assert_eq!(found.solids, [rect(0, 0, 2, 3), rect(2, 1, 1, 1)]);
    let rows: [&str; 8] = std::array::from_fn(|y| ["#.#.#.#.", ".#.#.#.#"][y % 2]);
    let found = drawn(&rows, &[("#", 1)], &solid).colliders();
    assert_eq!(found.solids.len(), 32);
    assert!(found.solids.iter().all(|rect| (rect.width, rect.height) == (1, 1)));
    assert_eq!((found.solids[0], found.solids[31]), (rect(0, 0, 1, 1), rect(7, 7, 1, 1)));
}

#[test]
fn rectangles_join_over_the_ends_of_words() {
    let gids: Vec<u32> = (0..200 * 3).map(|cell| u32::from((60..190).contains(&(cell % 200)))).collect();
    let mut map = tilemap(200, 3, vec![tileset(1, 1, &[(0, tile(Collision::Solid))])], vec![layer(200, 3, &gids)]);
    assert_eq!(map.colliders().solids, [rect(60, 0, 130, 3)]);
    map.set_gid(0, 128, 2, 0);
    assert_eq!(map.colliders().solids, [rect(60, 0, 130, 2), rect(60, 2, 68, 1), rect(129, 2, 61, 1)]);
    map.tilesets[0].tiles.insert(0, tile(Collision::OneWay));
    let runs = [rect(60, 0, 130, 1), rect(60, 1, 130, 1), rect(60, 2, 68, 1), rect(129, 2, 61, 1)];
    assert_eq!(map.colliders().one_ways, runs);
    map.tilesets[0].tiles.insert(0, named(Collision::None, "zone"));
    let zones = [rect(60, 0, 130, 2), rect(60, 2, 68, 1), rect(129, 2, 61, 1)];
    assert_eq!(triggers(&map.colliders()), zones.map(|zone| ("zone", zone)));
}

#[test]
fn one_way_tiles_join_to_runs() {
    let tiles = [(0, tile(Collision::OneWay)), (1, tile(Collision::Solid))];
    let mut map = drawn(&["--.-", "---.", "-#--"], &[("-", 1), ("#", 2)], &tiles);
    map.layers.push(layer(4, 3, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]));
    let found = map.colliders();
    let runs = [rect(0, 0, 2, 1), rect(3, 0, 1, 1), rect(0, 1, 3, 1), rect(0, 2, 1, 1), rect(2, 2, 1, 1)];
    assert_eq!(found.one_ways, runs);
    assert_eq!(found.solids, [rect(1, 2, 1, 1), rect(3, 2, 1, 1)]);
    assert_eq!(found.tile_count, 10);
}

#[test]
fn triggers_join_by_name() {
    let tiles = [(0, named(Collision::None, "a")), (1, named(Collision::None, "b")), (2, named(Collision::Solid, "a"))];
    let map = drawn(&["aabb", "aab.", "AA.."], &[("a", 1), ("b", 2), ("A", 3)], &tiles);
    let found = map.colliders();
    assert_eq!(triggers(&found), [("a", rect(0, 0, 2, 3)), ("b", rect(2, 0, 2, 1)), ("b", rect(2, 1, 1, 1))]);
    assert_eq!(found.solids, [rect(0, 2, 2, 1)]);
    assert_eq!(found.tile_count, 2);
    assert_eq!(found, map.colliders());
}

#[test]
fn equal_names_join_in_any_spelling() {
    let tiles = [(0, named(Collision::None, "caf\u{E9}")), (1, named(Collision::None, "cafe\u{301}"))];
    let map = drawn(&["ab"], &[("a", 1), ("b", 2)], &tiles);
    assert_eq!(triggers(&map.colliders()), [("caf\u{E9}", rect(0, 0, 2, 1))]);
}

#[test]
fn collisions_and_triggers_of_layers_join_independently() {
    let tiles = [
        (0, named(Collision::Solid, "solid")),
        (1, named(Collision::SlopeRight, "slope")),
        (2, named(Collision::Solid, "zone")),
        (3, named(Collision::OneWay, "solid")),
        (4, tile(Collision::Solid)),
    ];
    let invalid = layer(4, 3, &[3]);
    let overlay = hidden(layer(3, 2, &[3; 6]));
    let ground = layer(4, 3, &[1, 1, 2 | FLIP_HORIZONTAL, 4, 5, 1, 5, 4, 5, 5, 5, 0]);
    let later = layer(4, 1, &[0, 0, 2, 0]);
    let map = tilemap(4, 3, vec![tileset(1, 5, &tiles)], vec![invalid, overlay, ground, later]);
    let slope: &[Point] = &[[2.0, 1.0], [2.0, 0.0], [3.0, 1.0]];
    let one_ways = [rect(3, 0, 1, 1), rect(3, 1, 1, 1)];
    let full = map.colliders();
    assert_eq!(full.solids, [rect(0, 0, 2, 3), rect(2, 1, 1, 2)]);
    assert_eq!((full.one_ways.as_slice(), polygons(&full)), (&one_ways[..], vec![slope]));
    assert_eq!(triggers(&full), [("zone", rect(0, 0, 3, 2)), ("solid", rect(3, 0, 1, 2))]);
    assert_eq!(full.tile_count, 11);
    let clipped = map.colliders_in(rect(1, 0, 3, 2), None);
    assert_eq!(clipped.solids, [rect(1, 0, 1, 2), rect(2, 1, 1, 1)]);
    assert_eq!((clipped.one_ways.as_slice(), polygons(&clipped)), (&one_ways[..], vec![slope]));
    assert_eq!(triggers(&clipped), [("zone", rect(1, 0, 2, 2)), ("solid", rect(3, 0, 1, 2))]);
    assert_eq!(clipped.tile_count, 6);
}

#[test]
fn slopes_turn_with_their_tiles() {
    let tiles = [(0, tile(Collision::SlopeRight)), (1, tile(Collision::SlopeLeft))];
    let gids = [1, 1 | FLIP_HORIZONTAL, 2, 1 | FLIP_VERTICAL, 2 | FLIP_HORIZONTAL];
    let map = tilemap(5, 1, vec![tileset(1, 2, &tiles)], vec![layer(5, 1, &gids)]);
    let found = map.colliders();
    let expected = [
        [[0.0, 1.0], [1.0, 0.0], [1.0, 1.0]],
        [[1.0, 1.0], [1.0, 0.0], [2.0, 1.0]],
        [[2.0, 0.0], [3.0, 1.0], [2.0, 1.0]],
        [[4.0, 0.0], [4.0, 1.0], [3.0, 0.0]],
        [[5.0, 1.0], [4.0, 1.0], [5.0, 0.0]],
    ];
    assert_eq!(polygons(&found), expected);
    assert!(found.polygons.iter().all(|polygon| area(polygon) > 0.0));
    assert_eq!(map.collision(1, 0), Collision::SlopeLeft);
    assert_eq!(map.collision(3, 0), Collision::SlopeRight);
    assert_eq!(map.collision(4, 0), Collision::SlopeRight);
    assert_eq!((found.solids.len(), found.tile_count), (0, 5));
}

#[test]
fn custom_shapes_turn_with_their_tiles() {
    let shape: &[Point] = &[[0.0, 0.0], [0.5, 0.0], [0.5, 0.25], [0.0, 0.25]];
    let info = custom(&[shape, &[[0.0, 0.0], [1.0, 1.0]]]);
    let gids = [1, 1 | FLIP_HORIZONTAL, 1 | FLIP_DIAGONAL, 1 | FLIP_DIAGONAL | FLIP_HORIZONTAL, 1 | FLIP_VERTICAL];
    let found = tilemap(5, 1, vec![tileset(1, 1, &[(0, info)])], vec![layer(5, 1, &gids)]).colliders();
    let expected: [[Point; 2]; 5] = [
        [[0.0, 0.0], [0.5, 0.25]],
        [[1.5, 0.0], [2.0, 0.25]],
        [[2.0, 0.0], [2.25, 0.5]],
        [[3.75, 0.0], [4.0, 0.5]],
        [[4.0, 0.75], [4.5, 1.0]],
    ];
    assert_eq!(found.polygons.len(), 5);
    for (polygon, [low, high]) in found.polygons.iter().zip(expected) {
        assert_eq!(polygon.len(), 4);
        let edge =
            |axis: usize, pick: fn(f32, f32) -> f32| polygon.iter().map(|point| point[axis]).reduce(pick).unwrap();
        assert_eq!([edge(0, f32::min), edge(1, f32::min)], low);
        assert_eq!([edge(0, f32::max), edge(1, f32::max)], high);
        assert!(area(polygon) > 0.0);
    }
}

#[test]
fn small_shapes_far_from_the_origin_keep_their_winding() {
    let small = 0.03125;
    let info = custom(&[&[[0.0, 0.0], [small, 0.0], [small, small]]]);
    let side = 512;
    let all = FLIP_HORIZONTAL | FLIP_VERTICAL | FLIP_DIAGONAL;
    for flip in [0, FLIP_HORIZONTAL, FLIP_VERTICAL, FLIP_DIAGONAL, all] {
        let mut map = tilemap(side, side, vec![tileset(1, 1, &[(0, info.clone())])], Vec::new());
        map.layers.push(layer(side, side, &vec![0; (side * side) as usize]));
        map.set_gid(0, side - 1, side - 1, 1 | flip);
        let found = map.colliders_in(rect(side - 1, side - 1, 1, 1), None);
        let polygon = found.polygons.iter().next().unwrap();
        let [a, b] = [1, 2].map(|index| [0, 1].map(|axis| polygon[index][axis] - polygon[0][axis]));
        assert_eq!(polygon.len(), 3);
        assert!((a[0] * b[1] - a[1] * b[0] - small * small).abs() < 0.000001, "{flip}");
    }
}

fn paint(rects: impl Iterator<Item = TileRect>, width: usize, height: usize) -> Vec<u8> {
    let mut grid = vec![0; width * height];
    for rect in rects {
        for y in rect.y..rect.y + rect.height {
            for x in rect.x..rect.x + rect.width {
                let cell = &mut grid[y as usize * width + x as usize];
                assert_eq!(std::mem::replace(cell, 1), 0, "rectangles overlap at {x},{y}");
            }
        }
    }
    grid
}

#[test]
fn chunks_together_cover_the_same_cells_as_the_whole_map() {
    let (width, height) = (70, 45);
    let mut random = Random(99);
    let kinds = [1, 1, 1, 1, 1, 1, 2, 3 | FLIP_HORIZONTAL, 4, 0];
    let gids: Vec<u32> = (0..width * height).map(|_| kinds[random.below(10)]).collect();
    let tiles = [
        (0, tile(Collision::Solid)),
        (1, tile(Collision::OneWay)),
        (2, tile(Collision::SlopeRight)),
        (3, named(Collision::None, "t")),
    ];
    let mut map = tilemap(70, 45, vec![tileset(1, 4, &tiles)], vec![layer(70, 45, &gids)]);
    for (layer, x, y, gid) in [(0, 3, 4, 1), (0, 3, 5, 0), (0, 70, 0, 1), (5, 0, 0, 1), (0, -1, 0, 1)] {
        map.set_gid(layer, x, y, gid);
    }
    assert_eq!((map.layers[0].gid(3, 4), map.layers[0].gid(3, 5)), (1, 0));
    assert_eq!(map.layers[0].gids.len(), width * height);
    let whole = map.colliders();
    let mut chunks = Colliders::default();
    let mut shapes = 0;
    for y in (0..45).step_by(16) {
        for x in (0..70).step_by(16) {
            let chunk = map.colliders_in(rect(x, y, 16, 16), None);
            let zones = chunk.triggers.iter().map(|trigger| &trigger.rect);
            for rect in chunk.solids.iter().chain(&chunk.one_ways).chain(zones) {
                assert!(rect.x >= x && rect.y >= y && rect.x + rect.width <= x + 16 && rect.y + rect.height <= y + 16);
            }
            shapes += chunk.polygons.len();
            chunks.tile_count += chunk.tile_count;
            chunks.solids.extend(chunk.solids);
            chunks.one_ways.extend(chunk.one_ways);
            chunks.triggers.extend(chunk.triggers);
        }
    }
    let painted = |found: &Colliders| {
        let zones = found.triggers.iter().map(|trigger| trigger.rect);
        [
            paint(found.solids.iter().copied(), width, height),
            paint(found.one_ways.iter().copied(), width, height),
            paint(zones, width, height),
        ]
    };
    assert_eq!(painted(&chunks), painted(&whole));
    let solid = |cell: usize| map.collision((cell % width) as i64, (cell / width) as i64) == Collision::Solid;
    let blocked = map.blocked_grid();
    let expected: Vec<u8> = (0..blocked.len()).map(|cell| u8::from(blocked[cell] == 1 && solid(cell))).collect();
    assert_eq!(painted(&whole)[0], expected);
    assert_eq!((shapes, chunks.tile_count), (whole.polygons.len(), whole.tile_count));

    assert_eq!(map.colliders_in(rect(-10, -10, i64::MAX, i64::MAX), None), whole);
    assert_eq!(map.colliders_in(rect(i64::MAX, 0, i64::MAX, 4), None), Colliders::default());
    assert_eq!(map.colliders_in(rect(0, 0, -3, 4), None), Colliders::default());
    let corner = map.colliders_in(rect(64, 40, 100, 100), None);
    let inside =
        |rect: &TileRect| rect.x >= 64 && rect.y >= 40 && rect.x + rect.width <= 70 && rect.y + rect.height <= 45;
    assert!(corner.solids.iter().all(inside));
    assert!(corner.polygons.iter().flatten().all(|point| point[0] >= 64.0 && point[1] >= 40.0));
}

#[test]
fn a_code_table_stays_right_after_edits() {
    let tiles = [(0, tile(Collision::Solid)), (1, tile(Collision::OneWay)), (2, named(Collision::SlopeRight, "step"))];
    let mut map = drawn(&["#.=#", "s.##"], &[("#", 1), ("=", 2), ("s", 3)], &tiles);
    let codes = CodeTable::new(&map, 4);
    let (left, right) = (rect(0, 0, 2, 2), rect(2, 0, 2, 2));
    assert_eq!(map.colliders_in(left, Some(&codes)), map.colliders_in(left, None));
    let before = map.colliders_in(right, Some(&codes));
    assert_eq!(before, map.colliders_in(right, None));
    map.set_gid(0, 2, 0, 3);
    let after = map.colliders_in(right, Some(&codes));
    assert_ne!(after, before);
    assert_eq!(after, map.colliders_in(right, None));
    assert_eq!(triggers(&after), [("step", rect(2, 0, 1, 1))]);
}

#[test]
fn far_gids_find_the_same_colliders() {
    let tiles = [(0, tile(Collision::Solid)), (5, tile(Collision::OneWay)), (90, named(Collision::None, "t"))];
    let gids: Vec<u32> = (0..100).collect();
    let near = tilemap(10, 10, vec![tileset(1, 0, &tiles)], vec![layer(10, 10, &gids)]);
    let mut far = near.clone();
    far.tilesets[0].first_gid = GID_MASK - 95;
    far.layers[0].gids.iter_mut().for_each(|gid| *gid = (GID_MASK - 96).wrapping_add(*gid) & GID_MASK);
    assert_eq!(near.colliders(), far.colliders());
    assert_eq!(near.colliders().tile_count, 2);
}

#[test]
fn maps_over_the_limits_have_no_colliders() {
    let solid = [(0, tile(Collision::Solid))];
    let one = layer(1, 1, &[1]);
    let map = |layers: usize, tilesets: usize| {
        tilemap(1, 1, vec![tileset(1, 1, &solid); tilesets], vec![one.clone(); layers])
    };
    assert_eq!(map(MAX_LAYERS, 32).colliders().tile_count, 1);
    for map in [map(MAX_LAYERS + 1, 1), map(1, 33)] {
        assert_eq!(map.colliders(), Colliders::default());
        assert!(map.blocked_grid().is_empty());
    }
}

fn random_map(random: &mut Random) -> Tilemap {
    let kinds = [
        Collision::None,
        Collision::Solid,
        Collision::OneWay,
        Collision::SlopeLeft,
        Collision::SlopeRight,
        Collision::Custom,
    ];
    let numbers = [0.0, 1.0, -1.0, 0.5, 0.25, 1e30, f32::MAX, f32::INFINITY, f32::NEG_INFINITY, f32::NAN];
    let side = |random: &mut Random| if random.below(20) > 0 { random.below(25) as i64 } else { random.extreme() };
    let (width, height) = (side(random), side(random));
    let mut tilesets = Vec::new();
    for _ in 0..random.below(4) {
        let mut tiles = BTreeMap::new();
        for _ in 0..random.below(11) {
            let mut shapes = Vec::new();
            for _ in 0..random.below(3) {
                let corners = random.below(11);
                shapes.push((0..corners).map(|_| [numbers[random.below(10)], numbers[random.below(10)]]).collect());
            }
            let trigger = (random.below(3) == 0).then(|| format!("t{}", random.below(4)));
            tiles.insert(random.below(41) as u32, TileInfo { collision: kinds[random.below(6)], shapes, trigger });
        }
        let first_gid = if random.below(5) == 0 { random.gid() } else { 1 + random.below(20) as u32 };
        tilesets.push(Tileset {
            first_gid,
            tile_width: random.extreme(),
            tile_height: random.extreme(),
            columns: random.extreme(),
            tile_count: random.extreme(),
            margin: random.extreme(),
            spacing: random.extreme(),
            tiles,
            ..Tileset::default()
        });
    }
    let mut layers = Vec::new();
    for _ in 0..random.below(4) {
        let [width, height] = [width, height].map(|same| if random.below(3) > 0 { same } else { side(random) });
        let fits = (1..=64).contains(&width) && (1..=64).contains(&height);
        let cells = if fits { (width * height) as usize } else { random.below(17) };
        let cells = if random.below(5) == 0 { (cells + random.below(7)).saturating_sub(3) } else { cells };
        let gids: Vec<u32> = (0..cells).map(|_| random.gid()).collect();
        layers.push(TileLayer { collides: random.below(5) > 0, ..layer(width, height, &gids) });
    }
    Tilemap {
        width,
        height,
        tile_width: random.extreme(),
        tile_height: random.extreme(),
        tilesets,
        layers,
        objects: Vec::new(),
    }
}

#[test]
fn random_maps_give_colliders_and_grids_in_bounds() {
    let mut random = Random(5);
    let mut filled = 0;
    for _ in 0..20_000 {
        let mut map = random_map(&mut random);
        let [x, y, width, height] = [0; 4].map(|_| random.extreme());
        let whole = map.colliders();
        let part = map.colliders_in(TileRect { x, y, width, height }, None);
        for found in [&whole, &part] {
            for rect in found.solids.iter().chain(&found.one_ways) {
                assert!(rect.x >= 0 && rect.y >= 0 && rect.width > 0 && rect.height > 0);
                assert!(rect.x + rect.width <= map.width && rect.y + rect.height <= map.height);
            }
        }
        filled += usize::from(whole.tile_count > 0);
        let grid = map.blocked_grid();
        assert!(grid.is_empty() || grid.len() as i64 == map.width * map.height);
        for _ in 0..4 {
            map.collision(random.extreme(), random.extreme());
            map.set_gid(random.below(5), random.extreme(), random.extreme(), random.gid());
            map.info(random.gid());
            if let (Some(layer), Some(tileset)) = (map.layers.first(), map.tilesets.first()) {
                layer.gid(random.extreme(), random.extreme());
                tileset.source_rect(random.gid());
            }
        }
        for layer in map.layers.iter().filter(|layer| layer.has_valid_extent()) {
            assert_eq!(decode_gids(&encode_gids(&layer.gids), layer.gids.len()).as_ref(), Some(&layer.gids));
        }
    }
    assert!(filled > 2_000, "{filled}");
}

#[test]
fn random_512_map_merges_solid_tiles_and_builds_blocked_grid() {
    let side = 512usize;
    let mut state = 42u64;
    let mut next = || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let gids: Vec<u32> = (0..side * side)
        .map(|_| match next() % 100 {
            0..45 => 1,
            45..50 => 2,
            50..52 => 3,
            52..53 => 4,
            _ => 0,
        })
        .collect();
    let tiles = [
        (0, tile(Collision::Solid)),
        (1, tile(Collision::OneWay)),
        (2, tile(Collision::SlopeRight)),
        (3, named(Collision::None, "zone")),
    ];
    let map = tilemap(side as i64, side as i64, vec![tileset(1, 4, &tiles)], vec![layer(side as i64, side as i64, &gids)]);
    let colliders = map.colliders();
    let chunk = map.colliders_in(rect(256, 256, 16, 16), None);
    let grid = map.blocked_grid();
    assert_eq!(grid.len(), side * side);
    assert!(colliders.solids.len() < colliders.tile_count);
    assert!(chunk.solids.iter().all(|r| r.x >= 256 && r.y >= 256 && r.x + r.width <= 272 && r.y + r.height <= 272));
}
