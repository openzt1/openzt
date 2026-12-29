//! `zoo.on`: events are recorded where the game raises them, queued, and delivered at the next tick.
//!
//! Loading, starting a new game and tearing the world down raise nothing: they run under [`mute`], or while no game is
//! running, and [`clear`] drops what the replaced world had queued.
//!
//! Delivery in one tick is bounded in time as well as each handler call: what is left waits for the next tick, in order.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use mlua::{Function, IntoLua, Lua, Table};
use tracing::{error, warn};

use super::format::{Output, MAX_OUTPUT_BYTES};
use super::handles::{class_of_entity, Entity, EntityType};
use super::limits::{is_memory_error, is_memory_full, Budget, MEMORY_LIMIT};
use super::sandbox::LogRoom;
use super::set_memory_limit;
use crate::globals::{get_module_base, globals};
use crate::resource_manager::mod_config::get_openzt_config;
use crate::util::get_from_memory;

const WORLD_MGR_RVA: u32 = 0x0023_8040;
const GAME_MGR_RVA: u32 = 0x0023_8048;
/// The byte of the game manager that says a game is running.
const GAME_MGR_RUNNING: u32 = 0x4;
const GAME_MGR_ZOO_STATUS: u32 = 0x10;
const ENTITY_ID: u32 = 0x124;
const ENTITY_TYPE: u32 = 0x128;

/// Events waiting beyond this are dropped.
const MAX_QUEUED: usize = 1 << 14;
/// Failures in a row after which a handler is disabled.
const MAX_FAILURES: u32 = 5;
/// Handlers one state may register.
const MAX_HANDLERS: usize = 256;
/// The registry table holding a state's handlers, in the order of its [`Subscriptions`].
const HANDLERS: &str = "openzt.handlers";

const MONTH_STARTED: &str = "month_started";
const ENTITY_ADDED: &str = "entity_added";
const ENTITY_REMOVED: &str = "entity_removed";
const NAMES: [&str; 3] = [MONTH_STARTED, ENTITY_ADDED, ENTITY_REMOVED];

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Event {
    MonthStarted { year: u16, month: u16, day: u16 },
    EntityAdded { id: u32 },
    EntityRemoved { id: u32, entity_type: EntityType },
}

impl Event {
    fn name(&self) -> &'static str {
        match self {
            Event::MonthStarted { .. } => MONTH_STARTED,
            Event::EntityAdded { .. } => ENTITY_ADDED,
            Event::EntityRemoved { .. } => ENTITY_REMOVED,
        }
    }

    /// The table a handler is given, a new one for each call.
    fn payload(&self, lua: &Lua) -> mlua::Result<Table> {
        let payload = lua.create_table()?;
        match self {
            Event::MonthStarted { year, month, day } => payload.raw_set("date", date_table(lua, (*year, *month, *day))?)?,
            Event::EntityAdded { id } => payload.raw_set("entity", Entity::new(*id).into_lua(lua)?)?,
            Event::EntityRemoved { id, entity_type } => {
                payload.raw_set("id", *id)?;
                payload.raw_set("type", entity_type.clone().into_lua(lua)?)?;
            }
        }
        Ok(payload)
    }
}

/// A date as scripts have it, `{year, month, day}`.
pub(super) fn date_table(lua: &Lua, (year, month, day): (u16, u16, u16)) -> mlua::Result<Table> {
    let date = lua.create_table()?;
    date.raw_set("year", year)?;
    date.raw_set("month", month)?;
    date.raw_set("day", day)?;
    Ok(date)
}

/// Where delivery of the first queued event stopped when the tick's time ran out.
#[derive(Debug, Clone, Copy)]
struct Resume {
    /// The [`Listener::order`] of the state it stopped at.
    listener: usize,
    /// The next of that state's handlers, and how many it had when the event reached it.
    handler: usize,
    count: usize,
}

struct Pending {
    events: VecDeque<Event>,
    resume: Option<Resume>,
    muted: u32,
    /// Changes whenever the world the queued events happened in is replaced.
    generation: u32,
}

pub(crate) struct Queue(Mutex<Pending>);

impl Queue {
    pub(crate) const fn new() -> Self {
        Queue(Mutex::new(Pending { events: VecDeque::new(), resume: None, muted: 0, generation: 0 }))
    }

    fn pending(&self) -> MutexGuard<'_, Pending> {
        self.0.lock().unwrap()
    }

    pub(crate) fn push(&self, event: Event) {
        let mut pending = self.pending();
        if pending.muted > 0 || pending.events.len() >= MAX_QUEUED {
            return;
        }
        pending.events.push_back(event);
        if pending.events.len() == MAX_QUEUED {
            warn!("{MAX_QUEUED} events are waiting for the next tick; any more are dropped");
        }
    }

    /// Drops what is queued, as the world it happened in is gone.
    pub(crate) fn clear(&self) {
        let mut pending = self.pending();
        pending.events.clear();
        pending.resume = None;
        pending.generation = pending.generation.wrapping_add(1);
    }

    /// [`clear`](Self::clear)s, and ignores events until the returned guard is dropped.
    pub(crate) fn mute(&self) -> Mute<'_> {
        self.clear();
        self.pending().muted += 1;
        Mute(self)
    }

    fn is_empty(&self) -> bool {
        self.pending().events.is_empty()
    }

    /// The generation, how many events are waiting now, and where the first of them was left.
    fn begin(&self) -> (u32, usize, Option<Resume>) {
        let mut pending = self.pending();
        (pending.generation, pending.events.len(), pending.resume.take())
    }

    /// The first event, unless the world has been replaced since `generation`.
    fn pop(&self, generation: u32) -> Option<Event> {
        let mut pending = self.pending();
        if pending.generation != generation {
            return None;
        }
        pending.events.pop_front()
    }

    /// Puts a partly delivered event back at the head of the queue.
    fn defer(&self, generation: u32, event: Event, resume: Resume) {
        let mut pending = self.pending();
        if pending.generation == generation {
            pending.events.push_front(event);
            pending.resume = Some(resume);
        }
    }

    fn generation(&self) -> u32 {
        self.pending().generation
    }
}

#[must_use]
pub(crate) struct Mute<'a>(&'a Queue);

impl Drop for Mute<'_> {
    fn drop(&mut self) {
        self.0.pending().muted -= 1;
    }
}

static QUEUE: Queue = Queue::new();

/// Ignores events while the world is being replaced, and makes the old one's entity handles stale.
pub(crate) fn mute() -> Mute<'static> {
    super::handles::world_replaced();
    QUEUE.mute()
}

/// Drops the queued events, for a game that starts or stops.
pub(crate) fn clear() {
    QUEUE.clear();
}

fn global(rva: u32) -> u32 {
    get_from_memory(get_module_base("zoo.exe") as u32 + rva)
}

pub(super) fn game_running() -> bool {
    let manager = global(GAME_MGR_RVA);
    manager != 0 && get_from_memory::<u8>(manager + GAME_MGR_RUNNING) != 0
}

/// The ID of an entity whose joining or leaving `world` is an event.
fn reportable_id(world: u32, entity: u32) -> Option<u32> {
    // Unit tests have no game to read.
    if cfg!(test) || !cfg!(feature = "experimental") || world != global(WORLD_MGR_RVA) || !game_running() {
        return None;
    }
    class_of_entity(entity)?;
    Some(get_from_memory(entity + ENTITY_ID))
}

/// `entity` has joined `world`.
pub(crate) fn entity_added(world: u32, entity: u32) {
    if let Some(id) = reportable_id(world, entity) {
        QUEUE.push(Event::EntityAdded { id });
    }
}

/// `entity` is leaving `world`, and can still be read.
pub(crate) fn entity_removed(world: u32, entity: u32) {
    if let Some(id) = reportable_id(world, entity) {
        QUEUE.push(Event::EntityRemoved { id, entity_type: EntityType::of(get_from_memory(entity + ENTITY_TYPE)) });
    }
}

/// The finances at `zoo_status` have rolled over into a new month.
pub(crate) fn month_started(zoo_status: u32) {
    if cfg!(test) || !cfg!(feature = "experimental") || !game_running() || zoo_status != global(GAME_MGR_RVA) + GAME_MGR_ZOO_STATUS {
        return;
    }
    let (year, month, day) = globals().ztgamemgr().calendar_date();
    QUEUE.push(Event::MonthStarted { year, month, day });
}

/// Runs the handlers of the queued events, on the game thread.
pub(crate) fn deliver() {
    if QUEUE.is_empty() {
        return;
    }
    if !game_running() {
        QUEUE.clear();
        return;
    }
    let dev = get_openzt_config().dev;
    let handler_budget = Duration::from_millis(dev.script_time_budget_ms.into());
    super::deliver_queued(&QUEUE, handler_budget, Duration::from_millis(dev.script_tick_budget_ms.into()));
}

/// [`deliver`]s everything queued, however long it takes, so that a test does not depend on the machine's speed.
#[cfg(feature = "reimplementation-tests")]
pub(crate) fn deliver_all() {
    let handler_budget = Duration::from_millis(get_openzt_config().dev.script_time_budget_ms.into());
    super::deliver_queued(&QUEUE, handler_budget, Duration::MAX);
}

struct Subscription {
    event: &'static str,
    /// In a row; at [`MAX_FAILURES`] the handler is disabled.
    failures: u32,
}

#[derive(Default)]
struct Subscriptions(Vec<Subscription>);

/// Adds `on` to the API table of `lua`.
pub(super) fn register(lua: &Lua, api: &Table) -> mlua::Result<()> {
    lua.set_app_data(Subscriptions::default());
    api.raw_set("on", lua.create_function(|lua, (event, handler): (String, Function)| subscribe(lua, &event, handler))?)
}

fn subscribe(lua: &Lua, event: &str, handler: Function) -> mlua::Result<()> {
    let event = NAMES.into_iter().find(|name| *name == event).ok_or_else(|| mlua::Error::runtime(format!("no event is named `{event}`")))?;
    let count = lua.app_data_ref::<Subscriptions>().map_or(0, |subscriptions| subscriptions.0.len());
    if count >= MAX_HANDLERS {
        return Err(mlua::Error::runtime(format!("no more than {MAX_HANDLERS} handlers can be registered")));
    }
    let handlers = match lua.named_registry_value::<Option<Table>>(HANDLERS)? {
        Some(handlers) => handlers,
        None => {
            let handlers = lua.create_table()?;
            lua.set_named_registry_value(HANDLERS, &handlers)?;
            handlers
        }
    };
    handlers.raw_set(count + 1, handler)?;
    lua.app_data_mut::<Subscriptions>().expect("set when `on` was registered").0.push(Subscription { event, failures: 0 });
    Ok(())
}

/// The time one tick's delivery has.
struct Tick {
    started: Instant,
    budget: Duration,
    /// At least one handler runs each tick, so that delivery always advances.
    ran: bool,
}

impl Tick {
    fn is_spent(&self) -> bool {
        self.ran && self.started.elapsed() >= self.budget
    }
}

/// A state events are delivered to.
pub(super) struct Listener<'a> {
    lua: &'a Lua,
    pub name: &'a str,
    /// Its place in the delivery order, which stays its own when a state before it is disabled.
    order: usize,
    /// The limit a handler exceeded, after which the state is sent nothing more.
    pub failure: Option<String>,
}

impl<'a> Listener<'a> {
    pub fn new(lua: &'a Lua, name: &'a str, order: usize) -> Self {
        Listener { lua, name, order, failure: None }
    }

    /// Calls the handlers of `event`, from `resume` on if it was left here. Returns where it stopped if the tick's time
    /// ran out first.
    fn send(&self, event: &Event, resume: Option<Resume>, time_budget: Duration, tick: &mut Tick, current: impl Fn() -> bool) -> Result<Option<Resume>, String> {
        let registered = self.lua.app_data_ref::<Subscriptions>().map_or(0, |subscriptions| subscriptions.0.len());
        // Counted before any handler runs, so one registered for this event waits for the next. A state reset since
        // may have fewer.
        let (first, count) = resume.map_or((0, registered), |resume| (resume.handler, resume.count.min(registered)));
        for index in first..count {
            let wanted = self.lua.app_data_ref::<Subscriptions>().is_some_and(|subscriptions| {
                let subscription = &subscriptions.0[index];
                subscription.event == event.name() && subscription.failures < MAX_FAILURES
            });
            // A handler may have replaced the world, which the rest of the batch then says nothing about.
            if !wanted || !current() {
                continue;
            }
            if tick.is_spent() {
                return Ok(Some(Resume { listener: self.order, handler: index, count }));
            }
            tick.ran = true;
            self.call(index, event, time_budget)?;
        }
        Ok(None)
    }

    /// Runs one handler. An error counts against the handler; exceeding a limit is returned.
    fn call(&self, index: usize, event: &Event, time_budget: Duration) -> Result<(), String> {
        let lua = self.lua;
        lua.set_app_data(Budget::new(time_budget, Instant::now()));
        let result = lua
            .named_registry_value::<Table>(HANDLERS)
            .and_then(|handlers| handlers.raw_get::<Function>(index + 1))
            .and_then(|handler| handler.call::<()>(event.payload(lua)?));
        let budget = lua.remove_app_data::<Budget>().expect("set above and only borrowed while the handler runs");

        set_memory_limit(lua, 0);
        let exceeded = if budget.is_exceeded() {
            Some(budget.error().to_string())
        } else if let Some(e) = result.as_ref().err().filter(|e| is_memory_error(e)) {
            Some(e.to_string())
        } else {
            match is_memory_full(lua) {
                Ok(false) => None,
                Ok(true) => Some("the script's data filled the memory limit".to_string()),
                Err(e) => Some(format!("garbage collection failed: {e}")),
            }
        };
        set_memory_limit(lua, MEMORY_LIMIT);

        let mut subscriptions = lua.app_data_mut::<Subscriptions>().expect("set when `on` was registered");
        let subscription = &mut subscriptions.0[index];
        if let Some(e) = exceeded {
            subscription.failures = MAX_FAILURES;
            return Err(capped(&format!("its `{}` handler: {e}", event.name())));
        }
        match result {
            Ok(()) => subscription.failures = 0,
            Err(e) => {
                subscription.failures += 1;
                error!("mod `{}`: `{}` handler failed: {}", self.name, event.name(), capped(&e.to_string()));
                if subscription.failures >= MAX_FAILURES {
                    error!("mod `{}`: `{}` handler disabled after {MAX_FAILURES} failures in a row", self.name, event.name());
                }
            }
        }
        Ok(())
    }
}

fn capped(message: &str) -> String {
    let mut capped = Output::new(MAX_OUTPUT_BYTES);
    capped.push(message);
    capped.finish()
}

/// Delivers what `queue` holds, event by event, to each listener in turn, until `tick_budget` is spent. Events raised
/// meanwhile, and what there was no time for, stay queued.
pub(super) fn dispatch(queue: &Queue, listeners: &mut [Listener], time_budget: Duration, tick_budget: Duration) {
    let (generation, count, mut resume) = queue.begin();
    for listener in listeners.iter() {
        listener.lua.set_app_data(LogRoom::default());
    }
    let mut tick = Tick { started: Instant::now(), budget: tick_budget, ran: false };
    for _ in 0..count {
        let Some(event) = queue.pop(generation) else {
            return;
        };
        let from = resume.take();
        for listener in listeners.iter_mut() {
            if listener.failure.is_some() || from.is_some_and(|from| listener.order < from.listener) {
                continue;
            }
            let at = from.filter(|from| from.listener == listener.order);
            match listener.send(&event, at, time_budget, &mut tick, || queue.generation() == generation) {
                Ok(None) => {}
                Ok(Some(stopped)) => {
                    queue.defer(generation, event, stopped);
                    return;
                }
                Err(e) => listener.failure = Some(e),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::scripting::limited_lua;
    use crate::scripting::sandbox::{load_script, sandbox, ScriptFiles};

    const SHORT: Duration = Duration::from_millis(100);
    const LONG: Duration = Duration::from_secs(60);

    fn state(script: &str) -> Lua {
        let lua = limited_lua();
        let script = format!("local zoo = require('@openzt') {script}");
        let files: ScriptFiles = [("main.luau".to_string(), script.as_bytes().into())].into();
        sandbox(&lua, "test.events", Arc::new(files.clone())).unwrap();
        load_script(&lua, &files, "main.luau").unwrap().call::<()>(()).unwrap();
        lua
    }

    fn seen(lua: &Lua) -> String {
        lua.load("return table.concat(seen, ' ')").eval().unwrap()
    }

    fn deliver(queue: &Queue, states: &[&Lua], budget: Duration) -> Vec<Option<String>> {
        deliver_within(queue, states, budget, LONG)
    }

    fn deliver_within(queue: &Queue, states: &[&Lua], budget: Duration, tick_budget: Duration) -> Vec<Option<String>> {
        let mut listeners: Vec<Listener> = states.iter().enumerate().map(|(order, lua)| Listener::new(lua, "test.events", order)).collect();
        dispatch(queue, &mut listeners, budget, tick_budget);
        listeners.into_iter().map(|listener| listener.failure).collect()
    }

    /// Two states whose handlers note their state, themselves and the event in a shared list.
    fn noting_states(notes: &Arc<Mutex<Vec<String>>>) -> [Lua; 2] {
        ["first", "second"].map(|name| {
            let lua = state(
                "zoo.on('entity_added', function(e) note('a', e.entity:id()) end)
                zoo.on('entity_added', function(e) note('b', e.entity:id()) end)",
            );
            let notes = notes.clone();
            let note = lua.create_function(move |_, (handler, id): (String, u32)| {
                notes.lock().unwrap().push(format!("{name}-{handler}{id}"));
                Ok(())
            });
            lua.globals().set("note", note.unwrap()).unwrap();
            lua
        })
    }

    #[test]
    fn delivery_past_the_tick_s_time_goes_on_next_tick_in_order() {
        let queue = Queue::new();
        let notes = Arc::new(Mutex::new(Vec::new()));
        let [first, second] = noting_states(&notes);
        queue.push(Event::EntityAdded { id: 1 });
        // With no time at all, one handler runs a tick.
        for ran in 1..=3 {
            assert_eq!(deliver_within(&queue, &[&first, &second], LONG, Duration::ZERO), [None, None]);
            assert_eq!(notes.lock().unwrap().len(), ran);
        }
        // An event raised meanwhile waits behind what is left.
        queue.push(Event::EntityAdded { id: 2 });
        deliver(&queue, &[&first, &second], LONG);
        let expected = ["first-a1", "first-b1", "second-a1", "second-b1", "first-a2", "first-b2", "second-a2", "second-b2"];
        assert_eq!(*notes.lock().unwrap(), expected);
        assert!(queue.is_empty());
    }

    #[test]
    fn a_state_disabled_between_ticks_does_not_shift_the_others() {
        let queue = Queue::new();
        let notes = Arc::new(Mutex::new(Vec::new()));
        let [first, second] = noting_states(&notes);
        queue.push(Event::EntityAdded { id: 1 });
        for _ in 0..3 {
            deliver_within(&queue, &[&first, &second], LONG, Duration::ZERO);
        }
        dispatch(&queue, &mut [Listener::new(&second, "test.events", 1)], LONG, LONG);
        assert_eq!(*notes.lock().unwrap(), ["first-a1", "first-b1", "second-a1", "second-b1"]);
    }

    #[test]
    fn a_replaced_world_drops_what_a_tick_left() {
        let queue = Queue::new();
        let notes = Arc::new(Mutex::new(Vec::new()));
        let [first, _] = noting_states(&notes);
        queue.push(Event::EntityAdded { id: 1 });
        deliver_within(&queue, &[&first], LONG, Duration::ZERO);
        queue.clear();
        queue.push(Event::EntityAdded { id: 2 });
        deliver(&queue, &[&first], LONG);
        assert_eq!(*notes.lock().unwrap(), ["first-a1", "first-a2", "first-b2"]);
    }

    #[test]
    fn a_tick_s_time_disables_nothing() {
        let queue = Queue::new();
        let lua = state("seen = {} zoo.on('entity_added', function(e) pause() table.insert(seen, e.entity:id()) end)");
        let pause = lua.create_function(|_, ()| {
            std::thread::sleep(Duration::from_millis(20));
            Ok(())
        });
        lua.globals().set("pause", pause.unwrap()).unwrap();
        for id in 0..8 {
            queue.push(Event::EntityAdded { id });
        }
        let mut ticks = 0;
        while !queue.is_empty() {
            assert_eq!(deliver_within(&queue, &[&lua], LONG, Duration::from_millis(30)), [None]);
            ticks += 1;
        }
        assert!((3..=8).contains(&ticks), "{ticks} ticks");
        assert_eq!(seen(&lua), "0 1 2 3 4 5 6 7");
    }

    fn removed(id: u32) -> Event {
        Event::EntityRemoved { id, entity_type: EntityType { class: "animal", kind: "lion".into(), variant: "m".into(), address: 0 } }
    }

    fn month() -> Event {
        Event::MonthStarted { year: 2001, month: 2, day: 1 }
    }

    const RECORD: &str = "seen = {}
        zoo.on('entity_added', function(e) table.insert(seen, 'a' .. e.entity:id()) end)
        zoo.on('entity_removed', function(e) table.insert(seen, `r{e.id}:{e.type:kind()}:{e.type:variant()}`) end)
        zoo.on('month_started', function(e) table.insert(seen, `m{e.date.year}-{e.date.month}-{e.date.day}`) end)
        zoo.on('entity_added', function(e) table.insert(seen, 'b' .. e.entity:id()) end)";

    #[test]
    fn events_are_delivered_in_order_to_states_and_handlers_in_order() {
        let queue = Queue::new();
        for event in [removed(1), Event::EntityAdded { id: 2 }, month()] {
            queue.push(event);
        }
        let (first, second) = (state(RECORD), state(RECORD));
        second.load("table.insert(seen, 'second')").exec().unwrap();
        assert_eq!(deliver(&queue, &[&first, &second], LONG), [None, None]);
        assert_eq!(seen(&first), "r1:lion:m a2 b2 m2001-2-1");
        assert_eq!(seen(&second), "second r1:lion:m a2 b2 m2001-2-1");
        // Each event goes to every state before the next event goes to any.
        let order = "shared_order = {} zoo.on('entity_added', function(e) note(e.entity:id()) end)";
        let (first, second) = (state(order), state(order));
        let notes = Arc::new(Mutex::new(Vec::new()));
        for (name, lua) in [("first", &first), ("second", &second)] {
            let notes = notes.clone();
            let note = lua.create_function(move |_, id: u32| {
                notes.lock().unwrap().push(format!("{name}{id}"));
                Ok(())
            });
            lua.globals().set("note", note.unwrap()).unwrap();
        }
        queue.push(Event::EntityAdded { id: 1 });
        queue.push(Event::EntityAdded { id: 2 });
        deliver(&queue, &[&first, &second], LONG);
        assert_eq!(*notes.lock().unwrap(), ["first1", "second1", "first2", "second2"]);
    }

    #[test]
    fn muted_and_cleared_events_are_not_delivered() {
        let queue = Queue::new();
        let lua = state(RECORD);
        queue.push(removed(1));
        {
            let _outer = queue.mute();
            queue.push(removed(2));
            drop(queue.mute());
            queue.push(removed(3));
        }
        deliver(&queue, &[&lua], LONG);
        assert_eq!(seen(&lua), "");
        queue.push(removed(4));
        queue.clear();
        queue.push(removed(5));
        deliver(&queue, &[&lua], LONG);
        assert_eq!(seen(&lua), "r5:lion:m");
    }

    #[test]
    fn a_handler_that_replaces_the_world_ends_the_batch() {
        static REPLACED: Queue = Queue::new();
        let lua = state("seen = {} zoo.on('entity_added', function(e) table.insert(seen, e.entity:id()) replace() end) zoo.on('entity_added', function() table.insert(seen, 'late') end)");
        let replace = lua.create_function(|_, ()| {
            REPLACED.clear();
            Ok(())
        });
        lua.globals().set("replace", replace.unwrap()).unwrap();
        REPLACED.push(Event::EntityAdded { id: 1 });
        REPLACED.push(Event::EntityAdded { id: 2 });
        deliver(&REPLACED, &[&lua], LONG);
        assert_eq!(seen(&lua), "1");
    }

    #[test]
    fn events_raised_by_a_handler_wait_for_the_next_tick() {
        static RAISED: Queue = Queue::new();
        let lua = state("seen = {} zoo.on('entity_added', function(e) table.insert(seen, e.entity:id()) if e.entity:id() < 3 then raise(e.entity:id() + 1) end end)");
        let raise = lua.create_function(|_, id: u32| {
            RAISED.push(Event::EntityAdded { id });
            Ok(())
        });
        lua.globals().set("raise", raise.unwrap()).unwrap();
        RAISED.push(Event::EntityAdded { id: 1 });
        for expected in ["1", "1 2", "1 2 3", "1 2 3"] {
            deliver(&RAISED, &[&lua], LONG);
            assert_eq!(seen(&lua), expected);
        }
    }

    #[test]
    fn a_handler_registered_by_a_handler_starts_with_the_next_event() {
        let queue = Queue::new();
        let lua = state(
            "seen = {} local added = false
            zoo.on('entity_added', function(e)
                if not added then added = true zoo.on('entity_added', function(e) table.insert(seen, e.entity:id()) end) end
            end)",
        );
        queue.push(Event::EntityAdded { id: 1 });
        queue.push(Event::EntityAdded { id: 2 });
        deliver(&queue, &[&lua], LONG);
        assert_eq!(seen(&lua), "2");
    }

    #[test]
    fn a_handler_that_keeps_failing_is_disabled() {
        let queue = Queue::new();
        let lua = state(
            "seen = {} calls = 0 flaky = 0
            zoo.on('entity_added', function() calls += 1 error('broken') end)
            zoo.on('entity_added', function() flaky += 1 if flaky % 2 == 0 then error('sometimes') end end)
            zoo.on('entity_added', function(e) table.insert(seen, e.entity:id()) end)",
        );
        for id in 0..12 {
            queue.push(Event::EntityAdded { id });
        }
        assert_eq!(deliver(&queue, &[&lua], LONG), [None]);
        assert_eq!(lua.globals().get::<u32>("calls").unwrap(), MAX_FAILURES);
        assert_eq!(lua.globals().get::<u32>("flaky").unwrap(), 12);
        assert_eq!(seen(&lua), "0 1 2 3 4 5 6 7 8 9 10 11");
    }

    #[test]
    fn a_handler_that_exceeds_a_limit_stops_its_state_and_no_other() {
        for (script, budget, expected) in [
            ("while true do end", SHORT, "time budget"),
            ("while true do pcall(function() while true do end end) end", SHORT, "time budget"),
            ("local s = 'x' while true do s = s .. s end", LONG, "memory"),
            ("kept = {} pcall(function() while true do kept[#kept + 1] = { #kept } end end)", LONG, "memory"),
        ] {
            let queue = Queue::new();
            let bad = state(&format!("zoo.on('entity_added', function() {script} end)"));
            let good = state(RECORD);
            queue.push(Event::EntityAdded { id: 1 });
            queue.push(Event::EntityAdded { id: 2 });
            let failures = deliver(&queue, &[&bad, &good], budget);
            assert!(failures[0].as_ref().is_some_and(|e| e.contains(expected) && e.contains("entity_added")), "{script}: {failures:?}");
            assert_eq!(failures[1], None);
            assert_eq!(seen(&good), "a1 b1 a2 b2", "{script}");
        }
    }

    #[test]
    fn only_the_known_events_can_be_subscribed_to_and_not_without_end() {
        state(
            "assert(not pcall(zoo.on, 'day_started', print))
            assert(not pcall(zoo.on, 'entity_added', 1))
            assert(not pcall(zoo.on, 'entity_added'))
            for _ = 1, 256 do zoo.on('entity_added', function() end) end
            local ok, e = pcall(zoo.on, 'entity_added', function() end)
            assert(not ok and string.find(tostring(e), 'no more than 256', 1, true))",
        );
    }

    #[test]
    fn handles_are_equal_by_entity_and_cannot_be_changed() {
        let queue = Queue::new();
        let lua = state(
            "seen = {}
            local first
            zoo.on('entity_added', function(e)
                if first == nil then first = e.entity return end
                table.insert(seen, tostring(e.entity == first))
                table.insert(seen, tostring(e.entity))
                table.insert(seen, tostring(pcall(function() getmetatable(e.entity).__index = nil end)))
                table.insert(seen, tostring(pcall(function() e.entity.id = nil end)))
                table.insert(seen, tostring(e.entity:id()))
            end)",
        );
        for id in [7, 7, 8] {
            queue.push(Event::EntityAdded { id });
        }
        deliver(&queue, &[&lua], LONG);
        assert_eq!(seen(&lua), "true entity 7 false false 7 false entity 8 false false 8");
    }

    #[test]
    fn the_queue_is_bounded() {
        let queue = Queue::new();
        for id in 0..MAX_QUEUED as u32 + 10 {
            queue.push(Event::EntityAdded { id });
        }
        assert_eq!(queue.begin().1, MAX_QUEUED);
    }
}
