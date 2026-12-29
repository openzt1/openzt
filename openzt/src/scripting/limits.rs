//! What one chunk may use: time, enforced by Luau's interrupt, and memory.

use std::time::{Duration, Instant};

use mlua::{Lua, VmState};

/// Bytes the state may hold. The game is a 32-bit process, so a script must not be able to exhaust it.
pub const MEMORY_LIMIT: usize = 64 << 20;
/// A state still holding more than this after a collection has no room to work in.
pub const MEMORY_FULL: usize = MEMORY_LIMIT / 10 * 9;

/// A command at least this slow is not charged, so that `load_game` cannot fail a script after succeeding.
const SLOW_COMMAND: Duration = Duration::from_millis(100);
/// Slow commands a chunk may make before they are charged like anything else, so that a loop of them still ends.
pub const UNCHARGED_SLOW_COMMANDS: u32 = 16;

pub fn collect_garbage(lua: &Lua) -> mlua::Result<()> {
    // Twice, as the first call may only finish a cycle that was under way.
    lua.gc_collect()?;
    lua.gc_collect()
}

/// Whether what the state still holds leaves it no room to work in, after a collection. The caller lifts the limit.
pub fn is_memory_full(lua: &Lua) -> mlua::Result<bool> {
    if lua.used_memory() <= MEMORY_FULL {
        return Ok(false);
    }
    collect_garbage(lua)?;
    Ok(lua.used_memory() > MEMORY_FULL)
}

pub fn is_memory_error(error: &mlua::Error) -> bool {
    match error {
        mlua::Error::MemoryError(_) => true,
        mlua::Error::CallbackError { cause, .. } | mlua::Error::WithContext { cause, .. } => is_memory_error(cause),
        _ => false,
    }
}

/// The time the running chunk has left.
pub struct Budget {
    limit: Duration,
    deadline: Instant,
    uncharged: u32,
    exceeded: bool,
}

impl Budget {
    pub fn new(limit: Duration, now: Instant) -> Self {
        Budget { limit, deadline: now + limit, uncharged: UNCHARGED_SLOW_COMMANDS, exceeded: false }
    }

    /// Fails from the deadline on, every time: a `pcall` that catches the error cannot get past the next call, return
    /// or loop iteration.
    pub fn check(&mut self, now: Instant) -> mlua::Result<VmState> {
        if !self.exceeded && now < self.deadline {
            return Ok(VmState::Continue);
        }
        self.exceeded = true;
        Err(self.error())
    }

    pub fn command_ran(&mut self, took: Duration) {
        if took >= SLOW_COMMAND && self.uncharged > 0 {
            self.uncharged -= 1;
            self.deadline += took;
        }
    }

    pub fn is_exceeded(&self) -> bool {
        self.exceeded
    }

    pub fn error(&self) -> mlua::Error {
        mlua::Error::runtime(format!("script exceeded its time budget of {} ms", self.limit.as_millis()))
    }
}

/// Held by every command while its body runs.
#[doc(hidden)]
pub struct CommandTimer<'a> {
    lua: &'a Lua,
    started: Instant,
}

impl<'a> CommandTimer<'a> {
    pub fn start(lua: &'a Lua) -> Self {
        CommandTimer { lua, started: Instant::now() }
    }
}

impl Drop for CommandTimer<'_> {
    fn drop(&mut self) {
        if let Some(mut budget) = self.lua.app_data_mut::<Budget>() {
            budget.command_ran(self.started.elapsed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Duration = Duration::from_secs(5);

    #[test]
    fn expiry_is_permanent() {
        let start = Instant::now();
        let mut budget = Budget::new(LIMIT, start);
        assert!(budget.check(start + LIMIT - Duration::from_millis(1)).is_ok());
        assert!(!budget.is_exceeded());
        assert!(budget.check(start + LIMIT).is_err());
        budget.command_ran(LIMIT);
        assert!(budget.check(start).is_err() && budget.is_exceeded());
        assert!(budget.error().to_string().contains("time budget of 5000 ms"));
    }

    #[test]
    fn slow_commands_are_not_charged_until_there_are_too_many() {
        let start = Instant::now();
        let mut budget = Budget::new(LIMIT, start);
        let load = Duration::from_secs(60);
        for _ in 0..UNCHARGED_SLOW_COMMANDS {
            budget.command_ran(load);
        }
        let charged_from = start + load * UNCHARGED_SLOW_COMMANDS;
        assert!(budget.check(charged_from).is_ok());
        budget.command_ran(load);
        assert!(budget.check(charged_from + LIMIT).is_err());
    }

    #[test]
    fn quick_commands_are_charged() {
        let start = Instant::now();
        let mut budget = Budget::new(LIMIT, start);
        budget.command_ran(SLOW_COMMAND - Duration::from_millis(1));
        assert!(budget.check(start + LIMIT).is_err());
    }
}
