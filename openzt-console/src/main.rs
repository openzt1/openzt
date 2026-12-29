use clap::Parser;
use nanospinner::{Spinner, SpinnerHandle};
use openzt_console::{Response, read_response, write_request};
use std::io::{self, BufRead, IsTerminal, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

const EXIT_LUA_ERROR: u8 = 1;
const EXIT_CONNECTION_ERROR: u8 = 2;

/// How long a reply may take before the user is told why it might.
const PATIENCE: Duration = Duration::from_secs(3);
macro_rules! when_commands_wait {
    () => {
        "Commands wait while the game is minimised, playing a movie, or in the background with a dialog open or in \
fullscreen; switching to the game usually lets it continue. Still waiting. "
    };
}
/// For a command or script that has been sent.
const NO_REPLY_NOTICE: &str = concat!(
    "No reply yet: the game is not processing commands, or this one is still running. ",
    when_commands_wait!(),
    "A queued command runs even if you quit now."
);
/// For the `ping()` that is sent ahead of the first command.
const PING_NOTICE: &str = concat!(
    "No reply to the first ping yet: the game is not processing commands. ",
    when_commands_wait!(),
    "No command has been sent, so if you quit now it never runs."
);
/// [`PING_NOTICE`] for a spinner, which cannot redraw a wrapped line.
const PING_SPINNER_NOTICE: &str = "No reply: switch to the game. Command not sent; quit now and it never runs";

/// When and how to tell the user that a reply is late.
#[derive(Clone, Copy)]
struct Notices<'a> {
    patience: Duration,
    /// Whether stdout is a terminal; a spinner draws nothing otherwise.
    terminal: bool,
    /// Shows a notice, on the spinner if one is given.
    report: &'a dyn Fn(Option<&SpinnerHandle>, &str),
}

/// OpenZT Lua Console - Interactive runtime scripting console for Zoo Tycoon
///
/// Exits with 1 if the command or script raised a Lua error, and 2 if it could not be run.
#[derive(Parser, Debug)]
#[command(name = "openzt-console")]
#[command(author, version, about, long_about = None)]
struct Cli {
    /// Host address to connect to (default: 127.0.0.1:8080)
    #[arg(short = 'H', long, default_value = "127.0.0.1:8080")]
    host: String,

    /// Retry connection until successful
    #[arg(long)]
    wait: bool,

    /// Execute a single command and exit
    #[arg(long, conflicts_with = "file")]
    oneshot: Option<String>,

    /// Execute a Lua script file and exit
    #[arg(long)]
    file: Option<PathBuf>,
}

fn main() -> ExitCode {
    let notices = Notices {
        patience: PATIENCE,
        terminal: io::stdout().is_terminal(),
        report: &|spinner, notice| match spinner {
            Some(spinner) => spinner.update(notice),
            None => eprintln!("{notice}"),
        },
    };
    match run(&Cli::parse(), io::stdin().lock(), notices) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(EXIT_LUA_ERROR),
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::from(EXIT_CONNECTION_ERROR)
        }
    }
}

/// Returns `false` if a command or script run for `--oneshot`/`--file` raised a Lua error.
fn run(cli: &Cli, input: impl BufRead, notices: Notices) -> io::Result<bool> {
    // Read before connecting, so a bad path fails without waiting for the game.
    let script = match &cli.file {
        Some(path) => Some(read_script(path)?),
        None => cli.oneshot.clone(),
    };
    let mut stream = wait_for_ready(&cli.host, cli.wait, notices)?;
    match script {
        Some(code) => run_once(&mut stream, &code, notices),
        None => run_interactive(&mut stream, &cli.host, input, notices).map(|()| true),
    }
}

fn read_script(path: &Path) -> io::Result<String> {
    let text = std::fs::read_to_string(path).map_err(|err| io::Error::new(err.kind(), format!("cannot read {}: {err}", path.display())))?;
    // Some Windows editors add a byte order mark, which Lua rejects.
    Ok(text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text))
}

/// Sends `code` and returns the reply, calling `on_silence` once if none has arrived within `patience`.
fn execute(stream: &mut TcpStream, code: &str, patience: Duration, on_silence: impl FnOnce()) -> io::Result<Response> {
    write_request(stream, code)?;
    // Read on another thread: a read that times out can leave a Windows socket unusable.
    thread::scope(|scope| {
        let (sender, reply) = mpsc::channel();
        scope.spawn(move || sender.send(read_response(stream)));
        reply
            .recv_timeout(patience)
            .or_else(|_| {
                on_silence();
                reply.recv()
            })
            .expect("the reading thread always sends a result")
    })
}

/// Connects and sends `ping()` until the game answers.
fn wait_for_ready(host: &str, wait: bool, notices: Notices) -> io::Result<TcpStream> {
    let spinner = wait.then(|| Spinner::new("Waiting for console to initialise...").start());

    loop {
        if let Some(ref spinner) = spinner {
            spinner.update(&format!("Connecting to {host}..."));
        }
        let attempt = TcpStream::connect(host).and_then(|mut stream| {
            if let Some(ref spinner) = spinner {
                spinner.update("Waiting for server to respond...");
            }
            let response = execute(&mut stream, "ping()", notices.patience, || {
                let shown = spinner.as_ref().filter(|_| notices.terminal);
                (notices.report)(shown, if shown.is_some() { PING_SPINNER_NOTICE } else { PING_NOTICE });
            })?;
            if response.ok && response.text == "pong" {
                Ok(stream)
            } else {
                Err(io::Error::new(io::ErrorKind::InvalidData, format!("expected 'pong', got: {}", response.text)))
            }
        });
        match attempt {
            Ok(stream) => {
                if let Some(spinner) = spinner {
                    spinner.success_with(&format!("Connected to {host}"));
                }
                return Ok(stream);
            }
            Err(_) if wait => thread::sleep(Duration::from_secs(1)),
            Err(err) => return Err(err),
        }
    }
}

fn run_once(stream: &mut TcpStream, code: &str, notices: Notices) -> io::Result<bool> {
    let response = execute(stream, code, notices.patience, || (notices.report)(None, NO_REPLY_NOTICE))?;
    let text = newline_terminated(&response.text);
    if response.ok {
        print!("{text}");
        io::stdout().flush()?;
    } else {
        eprint!("{text}");
    }
    Ok(response.ok)
}

/// `text` ending in exactly one newline, unless it is empty.
fn newline_terminated(text: &str) -> String {
    if text.is_empty() { String::new() } else { format!("{}\n", text.trim_end_matches('\n')) }
}

fn run_interactive(stream: &mut TcpStream, host: &str, input: impl BufRead, notices: Notices) -> io::Result<()> {
    println!("Connected to server at {host}");
    let mut lines = input.lines();

    loop {
        print!("Enter a command: ");
        io::stdout().flush()?;
        let Some(line) = lines.next().transpose()? else {
            break;
        };

        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("quit") {
            break;
        } else if trimmed.is_empty() {
            continue;
        }

        let response = execute(stream, trimmed, notices.patience, || (notices.report)(None, NO_REPLY_NOTICE))?;
        println!("Server response: {}", response.text);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use openzt_console::{read_request, write_response};
    use std::net::TcpListener;
    use std::sync::mpsc::Receiver;
    use std::thread::JoinHandle;

    /// A stand-in game on a free port. Each entry of `connections` serves one connection, answering its requests with
    /// the given responses before closing it. Returns the requests received.
    fn fake_server(connections: Vec<Vec<Response>>) -> (String, JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let server = thread::spawn(move || {
            let mut requests = Vec::new();
            for responses in connections {
                let (mut stream, _) = listener.accept().unwrap();
                if responses.is_empty() {
                    requests.extend(read_request(&mut stream).unwrap());
                    continue;
                }
                for response in responses {
                    requests.extend(read_request(&mut stream).unwrap());
                    write_response(&mut stream, &response).unwrap();
                }
            }
            requests
        });
        (host, server)
    }

    /// A game that answers a ping and one command, each only once the client has reported that it is waiting. Returns
    /// each request with whether that report was on the spinner, and its text.
    fn stalled_server(noticed: Receiver<(bool, String)>) -> (String, JoinHandle<Vec<(String, bool, String)>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            ["pong", ""]
                .map(|reply| {
                    let request = read_request(&mut stream).unwrap().unwrap();
                    let (on_spinner, notice) = noticed.recv_timeout(Duration::from_secs(10)).expect("no notice");
                    write_response(&mut stream, &ok(reply)).unwrap();
                    (request, on_spinner, notice)
                })
                .into()
        });
        (host, server)
    }

    fn run_promptly(cli: &Cli) -> io::Result<bool> {
        let report = |_: Option<&SpinnerHandle>, _: &str| {};
        run(cli, io::empty(), Notices { patience: PATIENCE, terminal: false, report: &report })
    }

    fn ok(text: &str) -> Response {
        Response { ok: true, text: text.to_string() }
    }

    fn cli(host: &str, args: &[&str]) -> Cli {
        Cli::try_parse_from(["openzt-console", "--host", host].iter().chain(args)).unwrap()
    }

    #[test]
    fn non_empty_output_ends_in_one_newline() {
        for (text, expected) in [("", ""), ("1", "1\n"), ("printed\n", "printed\n"), ("a\n\nb\n\n", "a\n\nb\n"), ("\n", "\n")] {
            assert_eq!(newline_terminated(text), expected, "{text:?}");
        }
    }

    #[test]
    fn oneshot_reports_whether_the_command_succeeded() {
        for succeeded in [true, false] {
            let reply = Response { ok: succeeded, text: "reply".to_string() };
            let (host, server) = fake_server(vec![vec![ok("pong"), reply]]);
            assert_eq!(run_promptly(&cli(&host, &["--oneshot", "return 1"])).unwrap(), succeeded);
            assert_eq!(server.join().unwrap(), ["ping()", "return 1"]);
        }
    }

    #[test]
    fn file_sends_the_script_without_its_byte_order_mark() {
        let path = std::env::temp_dir().join(format!("openzt-console-test-{}.lua", std::process::id()));
        let script = format!("-- {}\nreturn 1\n", "long ".repeat(1000));
        std::fs::write(&path, format!("\u{feff}{script}")).unwrap();
        let (host, server) = fake_server(vec![vec![ok("pong"), ok("1")]]);
        let result = run_promptly(&cli(&host, &["--file", path.to_str().unwrap()]));
        std::fs::remove_file(&path).unwrap();
        assert!(result.unwrap());
        assert_eq!(server.join().unwrap(), ["ping()".to_string(), script]);
    }

    #[test]
    fn missing_file_fails_without_connecting() {
        let err = run_promptly(&cli("127.0.0.1:0", &["--wait", "--file", "no/such/script.lua"])).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn a_dropped_ping_is_an_error_unless_waiting() {
        let (host, server) = fake_server(vec![vec![]]);
        assert!(run_promptly(&cli(&host, &["--oneshot", "return 1"])).is_err());
        server.join().unwrap();

        let (host, server) = fake_server(vec![vec![], vec![ok("pong"), ok("")]]);
        assert!(run_promptly(&cli(&host, &["--wait", "--oneshot", "return 1"])).unwrap());
        assert_eq!(server.join().unwrap(), ["ping()", "ping()", "return 1"]);
    }

    #[test]
    fn a_late_reply_is_reported_once_and_still_read() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut stream = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (noticed, notice) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            read_request(&mut peer).unwrap();
            // Replies to the first request only once the client has said it is still waiting.
            notice.recv_timeout(Duration::from_secs(10)).expect("no notice");
            write_response(&mut peer, &ok("late")).unwrap();
            read_request(&mut peer).unwrap();
            write_response(&mut peer, &ok("prompt")).unwrap();
        });

        let response = execute(&mut stream, "slow", Duration::from_millis(20), || noticed.send(()).unwrap());
        assert_eq!(response.unwrap(), ok("late"));
        let response = execute(&mut stream, "quick", Duration::from_secs(10), || panic!("a prompt reply was reported"));
        assert_eq!(response.unwrap(), ok("prompt"));
        server.join().unwrap();
    }

    #[test]
    fn only_a_sent_command_is_said_to_run_after_quitting() {
        let path = std::env::temp_dir().join(format!("openzt-console-stall-{}.lua", std::process::id()));
        std::fs::write(&path, "return 1").unwrap();
        let file = path.to_str().unwrap();
        // Arguments, standard input, whether stdout is a terminal, and whether the ping's notice goes on the spinner.
        let cases: [(&[&str], &str, bool, bool); 6] = [
            (&["--oneshot", "return 1"], "", true, false),
            (&["--file", file], "", true, false),
            (&[], "return 1\nquit\n", true, false),
            (&["--wait", "--oneshot", "return 1"], "", true, true),
            (&["--wait", "--oneshot", "return 1"], "", false, false),
            (&["--wait"], "return 1\n", true, true),
        ];
        for (args, input, terminal, on_spinner) in cases {
            let (sender, noticed) = mpsc::channel();
            let (host, server) = stalled_server(noticed);
            let report = |spinner: Option<&SpinnerHandle>, notice: &str| {
                sender.send((spinner.is_some(), notice.to_string())).unwrap();
            };
            let notices = Notices { patience: Duration::from_millis(20), terminal, report: &report };
            assert!(run(&cli(&host, args), input.as_bytes(), notices).unwrap());
            let ping_notice = if on_spinner { PING_SPINNER_NOTICE } else { PING_NOTICE };
            let expected = [
                ("ping()".to_string(), on_spinner, ping_notice.to_string()),
                ("return 1".to_string(), false, NO_REPLY_NOTICE.to_string()),
            ];
            assert_eq!(server.join().unwrap(), expected, "{args:?}");
        }
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn oneshot_and_file_exclude_each_other() {
        assert!(Cli::try_parse_from(["openzt-console", "--oneshot", "a", "--file", "b"]).is_err());
    }
}
