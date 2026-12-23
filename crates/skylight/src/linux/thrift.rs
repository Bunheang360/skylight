//! Gives memory back while the island rests.

/// Hands back what the heap keeps for later.
pub fn rest() {
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Threads here do little, so they share two heaps rather than have one each.
pub fn start() {
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
    }
}
