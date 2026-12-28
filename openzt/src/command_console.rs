pub(crate) mod server;

use std::{
    net::TcpListener,
    sync::{
        Mutex, Once,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use openzt_console::{MAX_RESPONSE_BYTES, Response};
use openzt_detour_macro::detour_mod;
use std::sync::LazyLock;
use tracing::{error, info};

use self::server::Request;
#[cfg(feature = "tui")]
use crate::tui_console;

// A failed chunk's reply holds its printed output and its error, each capped on its own.
const _: () = assert!(2 * crate::scripting::MAX_OUTPUT_BYTES + 1024 <= MAX_RESPONSE_BYTES);

#[detour_mod]
pub mod zoo_console {
    use openzt_detour::generated::ztapp::UPDATE_SIM;
    use tracing::error;

    use super::{call_next_command, configured_address, start_server};

    #[detour(UPDATE_SIM)]
    unsafe extern "thiscall" fn zoo_zt_app_update_game(_this_ptr: *const u32, param_2: u32) {
        // Before the command, so that what a command causes reaches handlers at the next tick.
        if cfg!(feature = "experimental") {
            crate::scripting::events::deliver();
        }
        if cfg!(feature = "command-console") {
            start_server(configured_address);
            call_next_command();
        }
        unsafe { crate::ztapp::update_sim(_this_ptr as u32, param_2) }
    }

    pub fn init() {
        unsafe {
            if init_detours().is_err() {
                error!("Failed to initialize console detours");
            }
        };
    }
}

pub fn init() {
    let config = crate::resource_manager::mod_config::get_openzt_config();
    info!("Initializing Lua console on {}", config.dev.console_listen);
    crate::scripting::set_time_budget(config.dev.script_time_budget_ms);
    zoo_console::init();
}

static REQUESTS: LazyLock<(Sender<Request>, Mutex<Receiver<Request>>)> = LazyLock::new(|| {
    let (sender, receiver) = mpsc::channel();
    (sender, Mutex::new(receiver))
});

/// The sending end of the game thread's queue, for a server to feed.
pub fn request_sender() -> Sender<Request> {
    REQUESTS.0.clone()
}

/// Queues Lua code to run on the game thread. The result arrives on the returned channel, which may be dropped.
pub fn submit(code: String) -> Receiver<Response> {
    server::submit(&REQUESTS.0, code)
}

/// Executes the next Lua code from the request queue on the game thread
pub fn call_next_command() {
    server::run_next(&REQUESTS.1, |code| {
        info!("Executing Lua: {code}");

        let response = match crate::scripting::execute_lua(code) {
            Ok(text) => Response { ok: true, text },
            Err(text) => Response { ok: false, text },
        };

        #[cfg(feature = "tui")]
        tui_console::add_command_output(response.text.clone());

        response
    });
}

fn configured_address() -> String {
    crate::resource_manager::mod_config::get_openzt_config().dev.console_listen
}

/// Starts listening on the first call, on the address that call gives.
pub(crate) fn start_server(address: impl FnOnce() -> String) {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let listen_addr = address();
        let requests = request_sender();
        thread::spawn(move || match TcpListener::bind(&listen_addr) {
            Ok(listener) => server::serve(listener, requests),
            Err(err) => error!("Failed to bind socket {listen_addr}, console will not work: {err}"),
        });
    });
}
