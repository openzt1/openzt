//! The console's wire protocol, shared by the server in `openzt.dll` and the client.
//!
//! Each message is a frame: a little-endian `u32` payload length, then the payload. A request's payload is UTF-8 Lua
//! source. A response's payload is a status byte (0 success, 1 error) followed by UTF-8 text.

use std::io::{self, Read, Write};

pub const MAX_REQUEST_BYTES: usize = 1 << 20;
pub const MAX_RESPONSE_BYTES: usize = 4 << 20;

const STATUS_OK: u8 = 0;
const STATUS_ERROR: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub ok: bool,
    pub text: String,
}

pub fn write_request(writer: &mut impl Write, code: &str) -> io::Result<()> {
    write_frame(writer, &[code.as_bytes()], MAX_REQUEST_BYTES)
}

/// Returns `None` if the peer closed the connection between requests.
pub fn read_request(reader: &mut impl Read) -> io::Result<Option<String>> {
    let Some(payload) = read_frame(reader, MAX_REQUEST_BYTES)? else {
        return Ok(None);
    };
    String::from_utf8(payload).map(Some).map_err(|_| invalid_data("the request is not valid UTF-8"))
}

pub fn write_response(writer: &mut impl Write, response: &Response) -> io::Result<()> {
    let status = if response.ok { STATUS_OK } else { STATUS_ERROR };
    write_frame(writer, &[&[status], response.text.as_bytes()], MAX_RESPONSE_BYTES)
}

pub fn read_response(reader: &mut impl Read) -> io::Result<Response> {
    let Some(mut payload) = read_frame(reader, MAX_RESPONSE_BYTES)? else {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the server closed the connection"));
    };
    let ok = match payload.first() {
        Some(&STATUS_OK) => true,
        Some(&STATUS_ERROR) => false,
        _ => return Err(invalid_data("the response has no valid status byte")),
    };
    payload.remove(0);
    let text = String::from_utf8(payload).map_err(|_| invalid_data("the response is not valid UTF-8"))?;
    Ok(Response { ok, text })
}

fn invalid_data(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn write_frame(writer: &mut impl Write, parts: &[&[u8]], max: usize) -> io::Result<()> {
    let length: usize = parts.iter().map(|part| part.len()).sum();
    if length > max {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("message of {length} bytes is over the {max} byte limit")));
    }
    // One write per frame, so a frame is never held back waiting for the peer to acknowledge its header.
    let mut frame = Vec::with_capacity(4 + length);
    frame.extend_from_slice(&(length as u32).to_le_bytes());
    parts.iter().for_each(|part| frame.extend_from_slice(part));
    writer.write_all(&frame)?;
    writer.flush()
}

fn read_frame(reader: &mut impl Read, max: usize) -> io::Result<Option<Vec<u8>>> {
    let mut header = [0; 4];
    let read = loop {
        match reader.read(&mut header) {
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            result => break result?,
        }
    };
    if read == 0 {
        return Ok(None);
    }
    reader.read_exact(&mut header[read..])?;
    let length = u32::from_le_bytes(header) as usize;
    if length > max {
        return Err(invalid_data(format!("message of {length} bytes is over the {max} byte limit")));
    }
    let mut payload = vec![0; length];
    reader.read_exact(&mut payload)?;
    Ok(Some(payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(payload: &[u8]) -> Vec<u8> {
        let mut bytes = (payload.len() as u32).to_le_bytes().to_vec();
        bytes.extend_from_slice(payload);
        bytes
    }

    #[test]
    fn requests_round_trip_back_to_back() {
        let long = "x".repeat(100_000);
        let mut wire = Vec::new();
        for code in ["return 1", "", long.as_str()] {
            write_request(&mut wire, code).unwrap();
        }
        let mut reader = wire.as_slice();
        for code in ["return 1", "", long.as_str()] {
            assert_eq!(read_request(&mut reader).unwrap().as_deref(), Some(code));
        }
        assert_eq!(read_request(&mut reader).unwrap(), None);
    }

    #[test]
    fn responses_keep_their_status() {
        for response in [Response { ok: true, text: String::new() }, Response { ok: false, text: "Lua error: é".to_string() }] {
            let mut wire = Vec::new();
            write_response(&mut wire, &response).unwrap();
            assert_eq!(read_response(&mut wire.as_slice()).unwrap(), response);
        }
    }

    #[test]
    fn oversized_messages_are_refused_on_both_ends() {
        let mut wire = Vec::new();
        let err = write_request(&mut wire, &"x".repeat(MAX_REQUEST_BYTES + 1)).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert!(wire.is_empty());

        // Refused from the header alone, without allocating or waiting for the payload.
        let header = u32::MAX.to_le_bytes();
        assert_eq!(read_request(&mut header.as_slice()).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(read_response(&mut header.as_slice()).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn broken_messages_are_errors() {
        for cut in [&[5, 0][..], &[5, 0, 0, 0, b'a']] {
            assert_eq!(read_request(&mut &cut[..]).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
        }
        assert_eq!(read_request(&mut frame(&[0xff]).as_slice()).unwrap_err().kind(), io::ErrorKind::InvalidData);
        for payload in [&[][..], &[2, b'a'], &[0, 0xff]] {
            assert_eq!(read_response(&mut frame(payload).as_slice()).unwrap_err().kind(), io::ErrorKind::InvalidData);
        }
        assert_eq!(read_response(&mut [].as_slice()).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }
}
