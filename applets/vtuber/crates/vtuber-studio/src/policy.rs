// The verifier adds postconditions to these exact function bodies. Keep the
// arithmetic here independent of the floating point coordinate conversion.
pub const WIDTH: usize = 401;
pub const HEIGHT: usize = 321;
pub const COLUMNS: usize = 41;
pub const ROWS: usize = 33;

pub fn cell(x: usize, y: usize) -> usize {
    let col = if x < WIDTH { x } else { WIDTH - 1 };
    let row = if y < HEIGHT { y } else { HEIGHT - 1 };
    row * WIDTH + col
}

pub fn bilinear(x: usize, y: usize) -> usize {
    let col = if x < WIDTH - 1 { x } else { WIDTH - 2 };
    let row = if y < HEIGHT - 1 { y } else { HEIGHT - 2 };
    row * WIDTH + col
}

pub fn tile(x: usize, y: usize) -> usize {
    let col = if x < COLUMNS { x } else { COLUMNS - 1 };
    let row = if y < ROWS { y } else { ROWS - 1 };
    row * COLUMNS + col
}

pub fn debit(remaining: u64, size: u64) -> Option<u64> {
    if size <= remaining {
        Some(remaining - size)
    } else {
        None
    }
}
