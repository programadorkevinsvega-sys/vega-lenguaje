pub(super) fn frame_size(
    function: &str,
    local_count: usize,
    value_count: usize,
) -> Result<usize, Vec<String>> {
    let slot_count = local_count
        .checked_add(value_count)
        .ok_or_else(|| vec![format!("backend ASM: frame size overflow en '{function}'")])?;
    Ok(slot_count.saturating_mul(8).div_ceil(16) * 16)
}
