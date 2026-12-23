//! Gives memory back while the island rests.

unsafe extern "C" {
    fn malloc_zone_pressure_relief(zone: *mut core::ffi::c_void, goal: usize) -> usize;
}

/// Hands what the allocator keeps for later back to the system.
pub fn rest() {
    // No zone means every one, and no goal means as much as it can.
    unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
}
