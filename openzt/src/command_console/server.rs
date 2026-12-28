//! The console's TCP server and request queue. Nothing here needs the game, so it can be tested without it.

use std::{
    net::{IpAddr, TcpListener, TcpStream},
    sync::{
        Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use openzt_console::{Response, read_request, write_response};
use tracing::{info, warn};

/// A chunk waiting to run, with the channel its result goes back on.
pub struct Request {
    pub code: String,
    reply: Sender<Response>,
}

/// Queues `code` and returns the channel that will receive its result.
pub fn submit(requests: &Sender<Request>, code: String) -> Receiver<Response> {
    let (reply, response) = mpsc::channel();
    // Fails only if nothing will ever run requests again, which the caller sees as a closed reply channel.
    let _ = requests.send(Request { code, reply });
    response
}

/// Runs the oldest queued request, if there is one. Never blocks, so the game thread can call it every tick.
pub fn run_next(requests: &Mutex<Receiver<Request>>, execute: impl FnOnce(&str) -> Response) {
    // Held while the chunk runs: a chunk that pumps the game loop must not start the next request inside itself.
    let Ok(requests) = requests.try_lock() else {
        return;
    };
    let Ok(Request { code, reply }) = requests.try_recv() else {
        return;
    };
    let response = execute(&code);
    // The submitter may have gone away.
    let _ = reply.send(response);
}

/// Accepts clients until the process exits, giving each its own thread.
pub fn serve(listener: TcpListener, requests: Sender<Request>) {
    match listener.local_addr() {
        Ok(address) => {
            info!("Listening on {address}...");
            if !is_loopback(address.ip()) {
                warn!("The console is listening on {address}, which is not a loopback address: anyone who can reach it can run Lua in the game");
            }
        }
        Err(err) => warn!("Cannot read the console's listen address: {err}"),
    }

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let requests = requests.clone();
                thread::spawn(move || handle_client(stream, requests));
            }
            Err(err) => info!("Error accepting connection: {err}"),
        }
    }
}

fn is_loopback(address: IpAddr) -> bool {
    address.to_canonical().is_loopback()
}

fn handle_client(mut stream: TcpStream, requests: Sender<Request>) {
    loop {
        let code = match read_request(&mut stream) {
            Ok(Some(code)) => code,
            Ok(None) => break,
            Err(err) => {
                info!("Error reading from console client: {err}");
                // The stream can't be resynchronised, so say why before closing it.
                let _ = write_response(&mut stream, &Response { ok: false, text: format!("Bad request: {err}") });
                break;
            }
        };
        let Ok(response) = submit(&requests, code).recv() else {
            break;
        };
        if let Err(err) = write_response(&mut stream, &response) {
            info!("Error sending to console client: {err}");
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{io::Write, net::SocketAddr, time::Duration};

    use openzt_console::{read_response, write_request};

    use super::*;

    const TIMEOUT: Duration = Duration::from_secs(10);

    fn start() -> (SocketAddr, Receiver<Request>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (sender, requests) = mpsc::channel();
        thread::spawn(move || serve(listener, sender));
        (address, requests)
    }

    fn connect(address: SocketAddr) -> TcpStream {
        let stream = TcpStream::connect(address).unwrap();
        stream.set_read_timeout(Some(TIMEOUT)).unwrap();
        stream
    }

    fn answer(request: Request, ok: bool) {
        let text = format!("ran {}", request.code);
        request.reply.send(Response { ok, text }).unwrap();
    }

    fn expect(stream: &mut TcpStream, ok: bool, code: &str) {
        assert_eq!(read_response(stream).unwrap(), Response { ok, text: format!("ran {code}") });
    }

    #[test]
    fn concurrent_clients_get_their_own_replies() {
        let (address, requests) = start();
        let mut first = connect(address);
        let mut second = connect(address);
        write_request(&mut first, "first").unwrap();
        write_request(&mut second, "second").unwrap();

        let mut queued = [requests.recv_timeout(TIMEOUT).unwrap(), requests.recv_timeout(TIMEOUT).unwrap()];
        queued.sort_by(|a, b| a.code.cmp(&b.code));
        let [from_first, from_second] = queued;
        answer(from_second, false);
        expect(&mut second, false, "second");
        answer(from_first, true);
        expect(&mut first, true, "first");

        write_request(&mut first, "again").unwrap();
        answer(requests.recv_timeout(TIMEOUT).unwrap(), true);
        expect(&mut first, true, "again");
    }

    #[test]
    fn large_request_arrives_whole() {
        let (address, requests) = start();
        let mut stream = connect(address);
        let code = format!("return [[{}]]", "0123456789".repeat(10_000));
        write_request(&mut stream, &code).unwrap();
        let request = requests.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(request.code, code);
        answer(request, true);
        expect(&mut stream, true, &code);
    }

    #[test]
    fn client_that_disconnects_early_is_harmless() {
        let (address, requests) = start();
        let mut gone = connect(address);
        write_request(&mut gone, "abandoned").unwrap();
        drop(gone);
        answer(requests.recv_timeout(TIMEOUT).unwrap(), true);

        // One that leaves halfway through a request never queues it.
        connect(address).write_all(&[100, 0, 0, 0, b'x']).unwrap();

        let mut stream = connect(address);
        write_request(&mut stream, "next").unwrap();
        let request = requests.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(request.code, "next");
        answer(request, true);
        expect(&mut stream, true, "next");
    }

    #[test]
    fn oversized_request_is_refused_with_a_reason() {
        let (address, requests) = start();
        let mut stream = connect(address);
        stream.write_all(&u32::MAX.to_le_bytes()).unwrap();
        let response = read_response(&mut stream).unwrap();
        assert!(!response.ok && response.text.contains("byte limit"), "{response:?}");
        assert!(read_response(&mut stream).is_err(), "the connection stays open");
        assert!(requests.try_recv().is_err());
    }

    #[test]
    fn requests_run_one_at_a_time_in_arrival_order() {
        let (sender, requests) = mpsc::channel();
        let requests = Mutex::new(requests);
        let first = submit(&sender, "first".to_string());
        let second = submit(&sender, "second".to_string());
        drop(submit(&sender, "nobody is listening".to_string()));

        let echo = |code: &str| Response { ok: true, text: code.to_string() };
        run_next(&requests, |code| {
            run_next(&requests, |_| unreachable!("a request ran inside another"));
            echo(code)
        });
        assert_eq!(first.try_recv().unwrap().text, "first");
        assert!(second.try_recv().is_err());
        run_next(&requests, echo);
        assert_eq!(second.try_recv().unwrap().text, "second");
        run_next(&requests, echo);
        run_next(&requests, |_| unreachable!("the queue is empty"));
    }

    #[test]
    fn only_loopback_addresses_are_quiet() {
        for loopback in ["127.0.0.1", "127.1.2.3", "::1", "::ffff:127.0.0.1"] {
            assert!(is_loopback(loopback.parse().unwrap()), "{loopback}");
        }
        for exposed in ["0.0.0.0", "::", "192.168.1.2"] {
            assert!(!is_loopback(exposed.parse().unwrap()), "{exposed}");
        }
    }
}
