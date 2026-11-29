//! Renderer-only batching for streaming chunks. The Java game integrates chunks
//! individually in IsoChunkMap.updateInternal; the Rust wgpu renderer keeps
//! global (z, y, x) painter order by grouping consecutive rows into bands.
//! A changed chunk then invalidates only the affected y bands, not every GPU
//! instance belonging to the resident window.

/// Indices refer to the reordered GPU instance stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BandSlice {
    pub z: i32,
    pub phase: u8,
    pub y_band: i32,
    pub start: usize,
    pub end: usize,
}

/// Consecutive world-space groups of eight rows. Negative coordinates must use
/// Euclidean division, matching the chunk coordinate calculations.
/// Precondition: instances are in the existing global (z, y, x) painter order.
pub fn partition_bands(keys: &[PainterKey]) -> Vec<BandSlice> {
    let mut out: Vec<BandSlice> = Vec::new();
    for (i, (z, phase, y, _)) in keys.iter().enumerate() {
        let y_band = y.div_euclid(8);
        if let Some(last) = out.last_mut() {
            if (last.z, last.phase, last.y_band) == (*z, *phase, y_band) {
                last.end = i + 1;
                continue;
            }
        }
        out.push(BandSlice {
            z: *z,
            phase: *phase,
            y_band,
            start: i,
            end: i + 1,
        });
    }
    out
}

/// IsoCell.performRenderTiles: for every z, render all floor objects before
/// the square-ordered minus-floor objects and standing characters. Retain the
/// legacy order for existing marker/screenshot oracles.
pub type PainterKey = (i32, u8, i32, i32);

pub fn painter_order(
    meta: &[(i32, i32, i32, i32)],
    floor: &[bool],
    layered: bool,
) -> Vec<(usize, PainterKey)> {
    assert_eq!(
        meta.len(),
        floor.len(),
        "scene floor metadata is not aligned"
    );
    let mut ordered = Vec::with_capacity(meta.len());
    let mut start = 0;
    while start < meta.len() {
        let z = meta[start].2;
        let end = start + meta[start..].partition_point(|m| m.2 == z);
        for phase in 0..=u8::from(layered) {
            for i in start..end {
                if !layered || u8::from(!floor[i]) == phase {
                    let (x, y, z, _) = meta[i];
                    ordered.push((i, (z, phase, y, x)));
                }
            }
        }
        start = end;
    }
    ordered
}

/// The character belongs to the minus-floor pass of its current level.
/// Later floor squares of this level cannot paint over the character.
#[cfg(test)]
fn player_cut(keys: &[PainterKey], x: i32, y: i32, z: i32) -> usize {
    keys.partition_point(|key| *key <= (z, 1, y, x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streamed_instance_bands_preserve_painter_order_and_negative_rows() {
        let meta = [
            (0, -9, 0, -1),
            (1, -8, 0, -1),
            (2, -1, 0, -1),
            (0, 0, 0, -1),
            (2, 7, 0, -1),
            (0, 8, 0, -1),
            (0, -8, 1, -1),
            (1, 0, 1, -1),
        ];
        let keys = painter_order(&meta, &[false; 8], false)
            .into_iter()
            .map(|(_, k)| k)
            .collect::<Vec<_>>();
        let bands = partition_bands(&keys);
        assert_eq!(
            bands
                .iter()
                .map(|b| (b.z, b.y_band, b.start, b.end))
                .collect::<Vec<_>>(),
            vec![
                (0, -2, 0, 1),
                (0, -1, 1, 3),
                (0, 0, 3, 5),
                (0, 1, 5, 6),
                (1, -1, 6, 7),
                (1, 0, 7, 8)
            ]
        );
        // Concatenating the bands is exactly the original global instance order.
        assert_eq!(
            bands
                .iter()
                .flat_map(|b| b.start..b.end)
                .collect::<Vec<_>>(),
            (0..meta.len()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn ground_of_later_squares_is_before_character_but_foreground_objects_are_not() {
        let meta = [
            (0, 0, 0, 0),
            (0, 0, 0, 0),
            (1, 1, 0, 0),
            (1, 1, 0, 0),
            (0, 0, 1, 0),
            (0, 0, 1, 0),
        ];
        let floor = [true, false, true, false, true, false];
        let order = painter_order(&meta, &floor, true);
        assert_eq!(
            order.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
            [0, 2, 1, 3, 4, 5]
        );
        let keys = order.iter().map(|(_, k)| *k).collect::<Vec<_>>();
        let bands = partition_bands(&keys);
        assert_eq!(
            bands
                .iter()
                .map(|b| (b.z, b.phase, b.start, b.end))
                .collect::<Vec<_>>(),
            [(0, 0, 0, 2), (0, 1, 2, 4), (1, 0, 4, 5), (1, 1, 5, 6)]
        );
        assert_eq!(player_cut(&keys, 0, 0, 0), 3);
        assert_eq!(player_cut(&keys, 1, 1, 0), 4);
        assert_eq!(
            painter_order(&meta, &floor, false)
                .iter()
                .map(|(i, _)| *i)
                .collect::<Vec<_>>(),
            [0, 1, 2, 3, 4, 5]
        );
    }

    #[test]
    fn identical_instance_bands_avoid_all_gpu_writes() {
        let meta = [(0, 0, 0, 0), (1, 1, 0, 0), (8, 8, 0, 0)];
        let keys = painter_order(&meta, &[true, false, true], true)
            .into_iter()
            .map(|(_, k)| k)
            .collect::<Vec<_>>();
        assert_eq!(partition_bands(&keys), partition_bands(&keys));
    }
}
