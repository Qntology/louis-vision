//! What is drawn on a flat picture: buttons, icons, lines of text. No model and no names; only where the colour changes from one point to the next.
//!
//! The encoder knows roughly where a name belongs, in pieces wider than a button. A screen itself knows exactly where its things are. So the
//! encoder says how well a place fits, and the things that are drawn there say which places there are ([`best_drawn`]).
//! For the pictures of a camera this is the wrong tool: a boulder has edges all over.

use rayon::prelude::*;

use crate::frame::Rgb;
use crate::locate::Heat;

/// The longer side of the picture on which things are looked for: one size for all, as the widths below are in its points
const SIDE: u32 = 1280;
/// A step of colour between two neighbours that counts as an edge
const STEP: i16 = 24;
/// How far edges may lie apart and still belong to one thing, across and down: an icon, a line of text, a control with its label
const JOINED: [(usize, usize); 3] = [(3, 3), (11, 3), (19, 7)];
/// Smaller than this is a speck, in points
const SPECK: usize = 6;
/// Larger than these shares of the picture is an area, not a thing
const TALLEST: f32 = 0.25;
const WIDEST: f32 = 0.9;

/// A box as shares of the picture: left, top, right, bottom
pub type Drawn = [f32; 4];

/// Every thing drawn on the picture, each once, in a fixed order.
pub fn drawn(picture: &Rgb) -> Vec<Drawn> {
    let (w0, h0) = (picture.width, picture.height);
    if w0 < 2 || h0 < 2 || picture.data.len() != w0 as usize * h0 as usize * 3 {
        return Vec::new();
    }
    let factor = SIDE as f32 / w0.max(h0) as f32;
    let size = |n: u32| ((n as f32 * factor).round() as u32).max(2);
    let (w, h) = (size(w0), size(h0));
    let points: std::borrow::Cow<'_, [u8]> = if (w, h) == (w0, h0) {
        (&picture.data[..]).into()
    } else {
        let Some(open) = image::RgbImage::from_raw(w0, h0, picture.data.clone()) else { return Vec::new() };
        image::imageops::resize(&open, w, h, image::imageops::FilterType::CatmullRom).into_raw().into()
    };
    let (w, h) = (w as usize, h as usize);
    let differ = |a: usize, b: usize| (0..3).any(|c| (i16::from(points[3 * a + c]) - i16::from(points[3 * b + c])).abs() > STEP);
    let edges: Vec<bool> = (0..w * h).into_par_iter().map(|i| i % w > 0 && differ(i, i - 1) || i >= w && differ(i, i - w)).collect();
    let mut found: Vec<Drawn> = JOINED.par_iter().flat_map(|&(across, down)| {
        boxes(&closed(&edges, w, h, across, down), w, h).into_iter()
            .filter(|&(x0, y0, x1, y1)| x1 - x0 >= SPECK && y1 - y0 >= SPECK && ((y1 - y0) as f32) < TALLEST * h as f32 && ((x1 - x0) as f32) < WIDEST * w as f32)
            .map(|(x0, y0, x1, y1)| [x0 as f32 / w as f32, y0 as f32 / h as f32, x1 as f32 / w as f32, y1 as f32 / h as f32]).collect::<Vec<_>>()
    }).collect();
    found.sort_by(|a, b| a.iter().zip(b).map(|(x, y)| x.total_cmp(y)).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal));
    found.dedup();
    found
}

/// Along lines of `length` points, `stride` apart: a point is set when one at most `reach` away is (`any`), or when all of them are. What lies
/// outside the picture is not set for the first and set for the second, so closing loses nothing at the rim.
fn spread(map: &[bool], w: usize, h: usize, across: bool, reach: usize, any: bool) -> Vec<bool> {
    let (lines, length) = if across { (h, w) } else { (w, h) };
    let at = |line: usize, k: usize| if across { line * w + k } else { k * w + line };
    let mut out = vec![false; w * h];
    let mut before = vec![0u32; length + 1];
    for line in 0..lines {
        for k in 0..length {
            before[k + 1] = before[k] + u32::from(map[at(line, k)] == any);
        }
        for k in 0..length {
            let here = before[(k + reach + 1).min(length)] - before[k.saturating_sub(reach)];
            out[at(line, k)] = if any { here > 0 } else { here == 0 };
        }
    }
    out
}

/// Closing with a box: gaps narrower than it are filled.
fn closed(map: &[bool], w: usize, h: usize, across: usize, down: usize) -> Vec<bool> {
    let (x, y) = (across / 2, down / 2);
    let wide = spread(&spread(map, w, h, true, x, true), w, h, false, y, true);
    spread(&spread(&wide, w, h, true, x, false), w, h, false, y, false)
}

/// The boxes (ends excluded) of the parts that hang together, corners included.
fn boxes(map: &[bool], w: usize, h: usize) -> Vec<(usize, usize, usize, usize)> {
    let mut seen = vec![false; map.len()];
    let (mut out, mut open) = (Vec::new(), Vec::new());
    for start in 0..map.len() {
        if !map[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        open.push(start);
        let mut b = (w, h, 0, 0);
        while let Some(i) = open.pop() {
            let (x, y) = (i % w, i / w);
            b = (b.0.min(x), b.1.min(y), b.2.max(x + 1), b.3.max(y + 1));
            for ny in y.saturating_sub(1)..(y + 2).min(h) {
                for nx in x.saturating_sub(1)..(x + 2).min(w) {
                    let n = ny * w + nx;
                    if map[n] && !seen[n] {
                        seen[n] = true;
                        open.push(n);
                    }
                }
            }
        }
        out.push(b);
    }
    out
}

/// How well a place fits, between the middles of the pieces.
fn fit(heat: &Heat, x: f32, y: f32) -> f32 {
    let side = |share: f32, n: u32| {
        let at = (share * n as f32 - 0.5).clamp(0.0, (n - 1) as f32);
        (at.floor() as usize, (at.floor() as usize + 1).min(n as usize - 1), at.fract())
    };
    let ((x0, x1, u), (y0, y1, v)) = (side(x, heat.cols), side(y, heat.rows));
    let at = |x: usize, y: usize| heat.values[y * heat.cols as usize + x];
    (at(x0, y0) * (1.0 - u) + at(x1, y0) * u) * (1.0 - v) + (at(x0, y1) * (1.0 - u) + at(x1, y1) * u) * v
}

/// The thing whose whole box fits best, and how well. The mean over the box, not its best point: a large box that touches the right place is not it.
pub fn best_drawn(things: &[Drawn], heat: &Heat) -> Option<(Drawn, f32)> {
    if heat.cols == 0 || heat.rows == 0 || heat.values.len() != (heat.cols * heat.rows) as usize {
        return None;
    }
    let mean = |b: &Drawn| {
        let spots = [0.1, 0.3, 0.5, 0.7, 0.9].iter().flat_map(|u| [0.25, 0.5, 0.75].map(|v| (b[0] + u * (b[2] - b[0]), b[1] + v * (b[3] - b[1]))));
        spots.map(|(x, y)| fit(heat, x, y)).sum::<f32>() / 15.0
    };
    things.iter().map(|b| (*b, mean(b))).filter(|(_, fit)| fit.is_finite()).fold(None, |best: Option<(Drawn, f32)>, now| match best {
        Some(b) if b.1 >= now.1 => Some(b),
        _ => Some(now),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(w: u32, h: u32, things: &[(u32, u32, u32, u32)]) -> Rgb {
        let mut data = vec![240u8; (w * h * 3) as usize];
        for &(x0, y0, x1, y1) in things {
            for y in y0..y1 {
                for x in x0..x1 {
                    data[(3 * (y * w + x)) as usize..][..3].copy_from_slice(&[30, 60, 200]);
                }
            }
        }
        Rgb::new(w, h, data)
    }

    #[test]
    fn a_button_is_found_where_it_is_and_letters_become_a_line() {
        let letters: Vec<_> = (0..8).map(|i| (300 + 14 * i, 400, 308 + 14 * i, 416)).collect();
        let found = drawn(&paint(1280, 800, &[vec![(100, 100, 180, 130)], letters].concat()));
        let near = |b: &Drawn, w: [f32; 4]| b.iter().zip([w[0] / 1280.0, w[1] / 800.0, w[2] / 1280.0, w[3] / 800.0]).all(|(x, y)| (x - y).abs() < 0.004);
        assert!(found.iter().any(|b| near(b, [100.0, 100.0, 181.0, 131.0])), "{found:?}");
        assert!(found.iter().any(|b| near(b, [300.0, 400.0, 407.0, 417.0])), "the letters as one line: {found:?}");
        assert!(found.iter().any(|b| near(b, [300.0, 400.0, 309.0, 417.0])), "and one letter alone: {found:?}");
    }

    #[test]
    fn nothing_drawn_is_nothing_found_and_the_whole_picture_is_no_thing() {
        assert!(drawn(&paint(640, 400, &[])).is_empty());
        assert!(drawn(&paint(1280, 800, &[(10, 10, 1270, 790)])).is_empty());
        assert!(drawn(&Rgb { width: 4, height: 4, data: vec![0; 3] }).is_empty() && drawn(&paint(1, 1, &[])).is_empty());
    }

    #[test]
    fn a_thing_at_the_rim_keeps_its_place_and_the_size_of_the_picture_changes_nothing() {
        let (small, large) = (drawn(&paint(640, 400, &[(0, 0, 40, 20)])), drawn(&paint(2560, 1600, &[(0, 0, 160, 80)])));
        for found in [&small, &large] {
            assert!(found.iter().any(|b| b[0] < 0.07 && b[1] < 0.06 && (b[2] - 0.0625).abs() < 0.004 && (b[3] - 0.05).abs() < 0.006), "{found:?}");
        }
    }

    #[test]
    fn the_thing_that_fits_as_a_whole_wins() {
        let heat = Heat { cols: 4, rows: 2, values: vec![0.0, 1.0, 4.0, 1.0, 0.0, 0.0, 1.0, 0.0] };
        let (small, wide, far) = ([0.55, 0.1, 0.7, 0.4], [0.0, 0.0, 1.0, 0.5], [0.0, 0.6, 0.2, 0.9]);
        assert_eq!(best_drawn(&[wide, far, small], &heat).unwrap().0, small);
        assert!(best_drawn(&[], &heat).is_none());
        assert!(best_drawn(&[small], &Heat { cols: 0, rows: 0, values: vec![] }).is_none());
    }
}
