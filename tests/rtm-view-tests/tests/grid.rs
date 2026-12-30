use rtm_view::chart::grid_columns;

#[test]
fn grids_are_full_when_possible() {
    let columns = [0, 1, 2, 4, 6, 7, 8, 12, 16, 24, 32, 128].map(grid_columns);
    assert_eq!(columns, [1, 1, 2, 2, 3, 3, 4, 4, 4, 6, 8, 16]);
}
