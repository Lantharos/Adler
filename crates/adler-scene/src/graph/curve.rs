/// A piece of a line, as high as `ends` say on both sides, bent towards `bend` between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Piece {
    pub(super) left: f32,
    pub(super) width: f32,
    pub(super) ends: [f32; 2],
    pub(super) bend: f32,
}

impl Piece {
    fn straight(left: f32, width: f32, ends: [f32; 2]) -> Self {
        Self {
            left,
            width,
            ends,
            bend: middle(ends[0], ends[1]),
        }
    }

    /// The highest and lowest the piece reaches with a line this thick.
    pub(super) fn reach(&self, half: f32) -> [f32; 2] {
        let past = self.ends.map(|end| {
            let slope = 2.0 * (self.bend - end) / self.width;
            half * slope.hypot(1.0)
        });
        let [first, last] = self.ends;
        [
            (first - past[0]).min(last - past[1]).min(self.bend - half),
            (first + past[0]).max(last + past[1]).max(self.bend + half),
        ]
    }
}

fn middle(a: f32, b: f32) -> f32 {
    (a + b) * 0.5
}

/// A smooth line through heights that are a step apart, the last of them at `right`.
pub(super) fn pieces(heights: &[f32], step: f32, right: f32, mut emit: impl FnMut(Piece)) {
    let last = heights.len().saturating_sub(1);
    let known = |index: usize| {
        heights
            .get(index)
            .copied()
            .filter(|height| !height.is_nan())
    };
    for (index, &here) in heights.iter().enumerate() {
        if here.is_nan() {
            continue;
        }
        let x = right - (last - index) as f32 * step;
        let before = index.checked_sub(1).and_then(known);
        match (before, known(index + 1)) {
            (Some(before), Some(after)) => emit(Piece {
                left: x - step * 0.5,
                width: step,
                ends: [middle(before, here), middle(here, after)],
                bend: here,
            }),
            (Some(before), None) => emit(Piece::straight(
                x - step * 0.5,
                step * 0.5,
                [middle(before, here), here],
            )),
            (None, Some(after)) => {
                emit(Piece::straight(x, step * 0.5, [here, middle(here, after)]));
            }
            (None, None) => emit(Piece::straight(x - step * 0.5, step, [here; 2])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(heights: &[f32]) -> Vec<Piece> {
        let mut drawn = Vec::new();
        pieces(heights, 10.0, 40.0, |piece| drawn.push(piece));
        drawn
    }

    #[test]
    fn a_line_joins_up_from_its_first_value_to_its_last() {
        let line = drawn(&[4.0, 8.0, 2.0, 6.0, 5.0]);
        assert_eq!((line[0].left, line[0].ends[0]), (0.0, 4.0));
        for pair in line.windows(2) {
            assert_eq!(pair[0].left + pair[0].width, pair[1].left);
            assert_eq!(pair[0].ends[1], pair[1].ends[0]);
        }
        let last = line.last().unwrap();
        assert_eq!((last.left + last.width, last.ends[1]), (40.0, 5.0));
    }

    #[test]
    fn a_missing_value_leaves_a_gap() {
        let line = drawn(&[4.0, 8.0, f32::NAN, 6.0, 5.0]);
        let covered = |x: f32| {
            line.iter()
                .any(|piece| (piece.left..piece.left + piece.width).contains(&x))
        };
        assert!(covered(9.0) && covered(31.0));
        assert!(!covered(11.0) && !covered(29.0));
    }
}
