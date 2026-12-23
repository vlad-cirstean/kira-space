//! A converging edge bends into the claiming lane, in one pass or through patches across pages.

use super::*;

fn input<'a>(
    from: u32,
    to: u32,
    parent_offsets: &'a [u32],
    parent_rows: &'a [i32],
    resolved_slots: &'a [u32],
) -> LayoutInput<'a> {
    LayoutInput {
        from,
        to,
        parent_offsets,
        parent_rows,
        resolved_slots,
    }
}

fn apply(edges: &mut [Edge], patches: &[EdgePatch]) {
    for patch in patches {
        let edge = &mut edges[patch.edge as usize];
        edge.to_row = patch.to_row.unwrap_or(edge.to_row);
        edge.to_lane = patch.to_lane.unwrap_or(edge.to_lane);
    }
}

/// `feature` off `main`: rows 3 and 4 both parent row 5, the merge base.
#[test]
fn a_merge_in_converges_in_one_pass_and_across_pages() {
    let offsets = [0, 1, 2, 3, 4, 5, 5];
    let parents = [1, 4, 3, 5, 5];
    let mut frontier = Frontier::default();
    let one = layout_append(input(0, 6, &offsets, &parents, &[]), &mut frontier);
    assert_eq!(one.lane_of, [0, 0, 1, 1, 0, 0]);
    assert!(one.patches.is_empty());
    let converging = one.edges[3];
    assert_eq!(
        (converging.from_row, converging.to_row, converging.from_lane),
        (3, 5, 1)
    );
    assert_eq!((converging.to_lane, converging.run_lane), (0, 1));
    assert_eq!((one.edges[1].to_row, one.edges[1].to_lane), (4, 0));

    let mut frontier = Frontier::default();
    let first = layout_append(
        input(0, 4, &[0, 1, 2, 3, 4], &[1, -1, 3, -1], &[]),
        &mut frontier,
    );
    assert_eq!(first.lane_of, [0, 0, 1, 1]);
    assert_eq!(first.edges[1].to_row, UNRESOLVED_ROW);
    assert_eq!(first.edges[3].to_row, UNRESOLVED_ROW);
    let second = layout_append(input(4, 6, &offsets, &parents, &[1, 3]), &mut frontier);
    assert_eq!(second.lane_of, [0, 0]);
    let patch = |edge, to_row, to_lane| EdgePatch {
        edge,
        to_row,
        to_lane,
    };
    assert_eq!(
        second.patches,
        [
            patch(1, Some(4), None),
            patch(3, Some(5), None),
            patch(3, None, Some(0)),
        ]
    );
    let mut patched = first.edges.clone();
    apply(&mut patched, &second.patches);
    assert_eq!(patched, one.edges[..4]);
    assert_eq!(second.edges, one.edges[4..]);
}

/// Row 0 merges rows 1 and 3; row 2 also reaches row 3 down lane 0.
#[test]
fn a_branch_out_edge_that_converges_keeps_its_run_lane() {
    let offsets = [0, 2, 3, 4, 4];
    let parents = [1, 3, 2, 3];
    let mut frontier = Frontier::default();
    let one = layout_append(input(0, 4, &offsets, &parents, &[]), &mut frontier);
    let edge = one.edges[1];
    assert_eq!(
        (
            edge.from_row,
            edge.to_row,
            edge.from_lane,
            edge.run_lane,
            edge.to_lane
        ),
        (0, 3, 0, 1, 0)
    );

    let mut frontier = Frontier::default();
    let first = layout_append(
        input(0, 3, &[0, 2, 3, 4], &[1, -1, 2, -1], &[]),
        &mut frontier,
    );
    let second = layout_append(input(3, 4, &offsets, &parents, &[1, 3]), &mut frontier);
    let mut patched = first.edges.clone();
    apply(&mut patched, &second.patches);
    assert_eq!(patched, one.edges[..patched.len()]);
    assert_eq!((patched[1].run_lane, patched[1].to_lane), (1, 0));
}
