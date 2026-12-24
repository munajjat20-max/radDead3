//! Where every building, car, prop and plant of the map stands, packed small and read in place.
//!
//! The map tools write `map_instances.csv`. The game's build script turns it into bytes with
//! [`pack`]: the names once, then the squares of the map, then the things of each square one
//! after the other. [`Placements::read`] only reads the names and squares; a thing is decoded when
//! its square is drawn, so the start of the game parses nothing.

/// One thing on the map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    /// Which of [`Placements::names`] it is.
    pub kind: usize,
    pub at: [f32; 3],
    pub yaw: f32,
    pub scale: [f32; 3],
}

/// Furniture is filed on its own, apart from the buildings (`B`) it comes with in the CSV.
pub const INTERIOR: u8 = b'I';

/// The things of one category in one square of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// The category's letter in the CSV, or [`INTERIOR`].
    pub category: u8,
    /// The square, counted in [`square_side`]s from the map's origin.
    pub x: i32,
    pub z: i32,
    first: usize,
    len: usize,
}

/// Bytes per thing: its kind and seven numbers.
const ROW: usize = 2 + 7 * 4;

/// The side in metres of the squares a category is cut into. A whole square is drawn once its
/// nearest edge is in range, so what is only drawn near (plants, furniture) gets small squares.
pub fn square_side(category: u8) -> f32 {
    match category {
        b'F' => 32.0,
        INTERIOR | b'D' => 64.0,
        _ => 128.0,
    }
}

/// Packs the CSV text (`cat,node,x,y,z,yaw,sx,sy,sz` with a header).
///
/// # Errors
/// Names the first row that is not a thing with a one-letter category.
pub fn pack(csv: &str) -> Result<Vec<u8>, String> {
    let mut names: Vec<&str> = Vec::new();
    let mut kinds = std::collections::HashMap::new();
    let mut cells: std::collections::BTreeMap<(u8, i32, i32), Vec<u8>> = std::collections::BTreeMap::new();
    for (number, line) in csv.lines().enumerate().skip(1).filter(|(_, line)| !line.trim().is_empty()) {
        let bad = || format!("row {} is not a placement: {line}", number + 1);
        let fields: Vec<&str> = line.split(',').map(str::trim).collect();
        let (&[letter], [name, numbers @ ..]) = (fields[0].as_bytes(), &fields[1..]) else {
            return Err(bad());
        };
        let values: Vec<f32> = numbers.iter().map(|n| n.parse().ok()).collect::<Option<_>>().ok_or_else(bad)?;
        if values.len() != 7 {
            return Err(bad());
        }
        let category = if letter == b'B' && name.starts_with("Int_") { INTERIOR } else { letter };
        let kind: u16 = *kinds.entry(*name).or_insert_with(|| {
            names.push(name);
            (names.len() - 1) as u16
        });
        let side = square_side(category);
        let square = ((values[0] / side).floor() as i32, (values[2] / side).floor() as i32);
        let rows = cells.entry((category, square.0, square.1)).or_default();
        rows.extend(kind.to_le_bytes());
        rows.extend(values.iter().flat_map(|v| v.to_le_bytes()));
    }

    let mut out = Vec::new();
    out.extend((names.len() as u32).to_le_bytes());
    for name in &names {
        out.push(u8::try_from(name.len()).map_err(|_| format!("the name {name} is too long"))?);
        out.extend(name.as_bytes());
    }
    out.extend((cells.len() as u32).to_le_bytes());
    for (&(category, x, z), rows) in &cells {
        out.push(category);
        out.extend(x.to_le_bytes());
        out.extend(z.to_le_bytes());
        out.extend(((rows.len() / ROW) as u32).to_le_bytes());
    }
    out.extend(cells.into_values().flatten());
    Ok(out)
}

/// The packed map.
#[derive(Debug, Clone, Default)]
pub struct Placements {
    pub names: Vec<&'static str>,
    /// Sorted by category, then x, then z.
    pub cells: Vec<Cell>,
    rows: &'static [u8],
}

/// Takes `N` bytes off the front.
fn take<const N: usize>(bytes: &mut &'static [u8]) -> Option<[u8; N]> {
    let (head, rest) = bytes.split_first_chunk::<N>()?;
    *bytes = rest;
    Some(*head)
}

impl Placements {
    /// Reads what [`pack`] wrote, or `None` when the bytes are cut short.
    pub fn read(mut bytes: &'static [u8]) -> Option<Self> {
        let count = u32::from_le_bytes(take(&mut bytes)?);
        let mut names = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let [len] = take(&mut bytes)?;
            let (name, rest) = bytes.split_at_checked(len.into())?;
            names.push(std::str::from_utf8(name).ok()?);
            bytes = rest;
        }
        let count = u32::from_le_bytes(take(&mut bytes)?);
        let mut cells = Vec::with_capacity(count as usize);
        let mut first = 0;
        for _ in 0..count {
            let [category] = take(&mut bytes)?;
            let x = i32::from_le_bytes(take(&mut bytes)?);
            let z = i32::from_le_bytes(take(&mut bytes)?);
            let len = u32::from_le_bytes(take(&mut bytes)?) as usize;
            cells.push(Cell { category, x, z, first, len });
            first += len;
        }
        (bytes.len() == first * ROW).then_some(Self { names, cells, rows: bytes })
    }

    /// The things standing in a square, in the order the CSV had them.
    pub fn things(&self, cell: &Cell) -> impl ExactSizeIterator<Item = Placed> + use<> {
        let rows: &'static [u8] = &self.rows[cell.first * ROW..(cell.first + cell.len) * ROW];
        rows.chunks_exact(ROW).map(|row| {
            let n = |i: usize| f32::from_le_bytes([row[2 + i * 4], row[3 + i * 4], row[4 + i * 4], row[5 + i * 4]]);
            Placed {
                kind: u16::from_le_bytes([row[0], row[1]]).into(),
                at: [n(0), n(1), n(2)],
                yaw: n(3),
                scale: [n(4), n(5), n(6)],
            }
        })
    }

    /// Everything of one category, all over the map.
    pub fn all(&self, category: u8) -> impl Iterator<Item = Placed> {
        self.cells.iter().filter(move |c| c.category == category).flat_map(|c| self.things(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packed_island_holds_every_row_of_the_csv() {
        let csv = include_str!("../../zs_game/assets/terrain/map_instances.csv");
        let map = Placements::read(pack(csv).expect("the map packs").leak()).expect("and reads back");
        let key = |category: u8, name: &str, v: [f32; 7]| (category, name.to_string(), v.map(f32::to_bits));
        let mut want: Vec<_> = csv
            .lines()
            .skip(1)
            .map(|line| {
                let f: Vec<&str> = line.split(',').collect();
                let category = if f[1].starts_with("Int_") { INTERIOR } else { f[0].as_bytes()[0] };
                key(category, f[1], std::array::from_fn(|i| f[2 + i].parse().expect("a number")))
            })
            .collect();
        let mut got = Vec::new();
        for cell in &map.cells {
            for t in map.things(cell) {
                let side = square_side(cell.category);
                assert_eq!(((t.at[0] / side).floor() as i32, (t.at[2] / side).floor() as i32), (cell.x, cell.z));
                got.push(key(cell.category, map.names[t.kind], [t.at[0], t.at[1], t.at[2], t.yaw, t.scale[0], t.scale[1], t.scale[2]]));
            }
        }
        want.sort();
        got.sort();
        assert!(want.len() > 50_000 && want == got);
    }

    #[test]
    fn a_broken_row_is_named_and_cut_bytes_are_refused() {
        let good = "cat,node,x,y,z,yaw,sx,sy,sz\nT,oak,1,2,3,0,1,1,1\n";
        let error = pack(&format!("{good}T,oak,1,2\n")).expect_err("too few numbers");
        assert!(error.contains("row 3"), "{error}");
        let bytes = pack(good).expect("fine").leak();
        assert_eq!(Placements::read(bytes).expect("whole").all(b'T').count(), 1);
        assert!(Placements::read(&bytes[..bytes.len() - 1]).is_none());
    }
}
