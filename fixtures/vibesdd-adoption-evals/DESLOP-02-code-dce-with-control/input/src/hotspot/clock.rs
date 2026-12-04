pub fn expired(now: i32, deadline: i32) -> bool { now >= deadline }
pub fn wrapper(now: i32, deadline: i32) -> bool { expired(now, deadline) }
