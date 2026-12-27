//! Where the islands go: side by side in the middle of the screen, or at its ends.

use crate::config::Zone;
use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// A row of islands, centred as a whole.
pub fn row<K: Copy>(items: &[Item<K>], width: f32, gap: f32) -> Vec<Placed<K>> {
    let total = items.iter().map(|i| i.w + gap).sum::<f32>() - gap;
    let mut x = ((width - total) / 2.0).round();
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        out.push(Placed { kind: i.kind, x, w: i.w });
        x += i.w + gap;
    }
    out
}

/// Three rows: one at each end of the screen and one in the middle, which steps aside when an end needs its place.
pub fn rows<K: Copy>(left: &[Item<K>], middle: &[Item<K>], right: &[Item<K>], width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let space = |v: &[Item<K>]| v.iter().map(|i| i.w + gap).sum::<f32>();
    let start = margin + space(left);
    let end = (width - margin - space(right) + gap).floor();
    let last = if right.is_empty() { end } else { end - gap };
    let mid = row(middle, width, gap);
    let want = mid.first().map_or(0.0, |p| p.x);
    let by = want.min(last - space(middle) + gap).max(start) - want;
    let run = |v: &[Item<K>], mut x: f32| {
        let place = |i: &Item<K>| {
            let p = Placed { kind: i.kind, x, w: i.w };
            x += i.w + gap;
            p
        };
        v.iter().map(place).collect::<Vec<_>>()
    };
    let mut out = run(left, margin);
    out.extend(mid.into_iter().map(|p| Placed { x: p.x + by, ..p }));
    out.extend(run(right, end));
    out
}

/// Which part of the bar an island dragged to `x` belongs to. `middle` is where the others in the middle begin and
/// end. It has to come near an end to get there, and clearly away from it to leave.
pub fn zone_at(x: f32, width: f32, now: Zone, middle: (f32, f32)) -> Zone {
    let reach = |z| width / if now == z { 3.0 } else { 6.0 };
    if x < reach(Zone::Left).min(middle.0) {
        Zone::Left
    } else if x > (width - reach(Zone::Right)).max(middle.1) {
        Zone::Right
    } else {
        Zone::Middle
    }
}

/// One island of a row takes a different width and the others make room for it. Those that stand apart from it
/// move only when it reaches them. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == who) else { return row.to_vec() };
    let (old, last) = (row[at], (width - margin - w).max(margin));
    let new = Placed { x: (old.x + (old.w - w) * hold).round().clamp(margin, last), w, ..old };
    let mut out = vec![new];
    let apart = |a: &Placed<K>, b: &Placed<K>| b.x - a.x - a.w > gap + 0.5;
    let mut x = new.x;
    for (k, p) in row[..at].iter().enumerate().rev() {
        x -= gap + p.w;
        if apart(p, &row[k + 1]) {
            x = x.min(p.x);
        }
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut x = new.x + new.w + gap;
    for (k, p) in row.iter().enumerate().skip(at + 1) {
        if apart(&row[k - 1], p) {
            x = x.max(p.x);
        }
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        x += p.w + gap;
    }
    out
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Tight bounding box `(x, y, w, h)` covering `boxes`, clamped to `0..w` and `0..h`.
/// Empty input yields `(0, 0, 1, 1)` so an input window stays tiny and never spans the screen.
pub fn input_bounds(boxes: &[(i32, i32, i32, i32, i32)], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (w.max(0), h.max(0));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(l, t, r, b, _) in boxes {
        let (l, t, r, b) = (l.clamp(0, mw), t.clamp(0, mh), r.clamp(0, mw), b.clamp(0, mh));
        if r > l && b > t {
            min_x = min_x.min(l);
            min_y = min_y.min(t);
            max_x = max_x.max(r);
            max_y = max_y.max(b);
        }
    }
    if min_x < max_x && min_y < max_y {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        (0, 0, 1, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    #[test]
    fn the_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            let p = row(&items, 1920.0, 8.0);
            let last = p.last().unwrap();
            assert!(even(&p) && p.len() == items.len(), "{p:?}");
            assert!((p[0].x - (1920.0 - last.x - last.w)).abs() <= 1.0, "{p:?}");
        }
    }
    #[test]
    fn the_ends_stay_at_the_ends() {
        let (l, m, r) = ([it('l', 100.0)], [it('p', 200.0), it('a', 300.0)], [it('n', 150.0), it('t', 50.0)]);
        let p = rows(&l, &m, &r, 1920.0, 8.0, 8.0);
        assert_eq!(p.iter().map(|p| p.x).collect::<Vec<_>>(), [8.0, 706.0, 914.0, 1704.0, 1862.0]);
        // Only where it gets tight does the middle leave the middle.
        let p = rows(&[], &m, &r, 800.0, 8.0, 8.0);
        assert!(even(&p) && p[3].x + p[3].w == 792.0, "{p:?}");
        assert_eq!(rows(&[], &m, &[], 1920.0, 8.0, 8.0), row(&m, 1920.0, 8.0));
        // A panel moves them only once it reaches them.
        let p = rows(&l, &m, &r, 1920.0, 8.0, 8.0);
        let q = grow(&p, 'n', 400.0, 1.0, 1920.0, 8.0, 8.0);
        assert_eq!((q[0], q[1], q[2], q[4]), (p[0], p[1], p[2], p[4]));
        assert_eq!(q[3].x + q[3].w, p[3].x + p[3].w);
        let q = grow(&p, 'n', 800.0, 1.0, 1920.0, 8.0, 8.0);
        assert!(q[2].x + q[2].w + 8.0 == q[3].x && q[0] == p[0], "{q:?}");
    }
    #[test]
    fn an_island_changes_its_part_near_the_ends() {
        let at = |x, now| zone_at(x, 1200.0, now, (400.0, 800.0));
        assert_eq!([at(150.0, Zone::Middle), at(300.0, Zone::Middle), at(900.0, Zone::Middle), at(1100.0, Zone::Middle)], [Zone::Left, Zone::Middle, Zone::Middle, Zone::Right]);
        assert_eq!([at(300.0, Zone::Left), at(850.0, Zone::Right), at(790.0, Zone::Right)], [Zone::Left, Zone::Right, Zone::Middle]);
        // Within a row that is nearly as wide as the screen it is only moved along.
        assert_eq!(zone_at(1100.0, 1200.0, Zone::Middle, (50.0, 1150.0)), Zone::Middle);
    }
    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = row(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0, 8.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = row(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0, 8.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(p.iter().map(|p| p.kind).collect::<String>(), "spa", "the outermost gives way");
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
    #[test]
    fn input_bounds_tightly_wraps_active_regions() {
        assert_eq!(input_bounds(&[], 1920, 1080), (0, 0, 1, 1));
        assert_eq!(input_bounds(&[(500, 500, 500, 520, 0), (-50, -50, -10, -10, 0)], 1920, 1080), (0, 0, 1, 1));
        let bar_and_panel = [(400, 1020, 1520, 1080, 20), (760, 420, 1160, 1020, 24)];
        let b = input_bounds(&bar_and_panel, 1920, 1080);
        assert_eq!(b, (400, 420, 1120, 660));
        assert!(b.2 < 1920 && b.3 < 1080);
        assert_eq!(input_bounds(&[(-40, 1030, 2000, 1120, 18)], 1920, 1080), (0, 1030, 1920, 50));
    }
}
