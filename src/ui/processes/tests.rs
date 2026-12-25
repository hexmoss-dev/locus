use super::*;

#[test]
fn pid_column_maps_without_gpu() {
    let cols = visible_columns(800.0, false);
    assert_eq!(cols.get(4), Some(&ProcessSortColumn::Pid));

    let with_gpu = visible_columns(800.0, true);
    assert_eq!(with_gpu.get(4), Some(&ProcessSortColumn::Gpu));
    assert_eq!(with_gpu.get(5), Some(&ProcessSortColumn::Pid));
}
