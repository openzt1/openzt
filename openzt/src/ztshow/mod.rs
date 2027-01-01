pub(crate) mod layout;
pub mod events;
pub mod info;
pub mod mgr;
pub mod persistence;
pub mod script;
pub mod script_state;
pub mod show;
pub mod state;
pub mod tick;
pub mod ui;

pub use events::*;
pub use info::*;
pub use persistence::*;
pub use show::*;
#[cfg(feature = "reimplementation-tests")]
pub use tick::*;

pub fn init() {
    show::init();
    events::init();
    persistence::init();
    tick::init();
    info::init();
    mgr::init();
    script::init();
    state::init();
    script_state::init();
    ui::init();
}

#[cfg(feature = "reimplementation-tests")]
pub(crate) use show::live_support;
