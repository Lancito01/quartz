//! The part of WebSocket (RFC 6455) that GlazeWM's local IPC needs: text both ways, pings, and closing.

/// The biggest message taken, so that a broken length can't ask for all the memory.
const MAX: usize = 32 << 20;

pub fn handshake(host: &str) -> String {
    // The key only has to be 16 bytes in Base64. On a local connection it protects nothing.
    format!(
        "GET / HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: V2luZG93QmFyVHJpYWwhIQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    )
}

/// The length of the server's answer in `bytes`, or `None` while it's incomplete.
pub fn handshake_end(bytes: &[u8]) -> Option<Result<usize, &'static str>> {
    let end = bytes.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    let first = bytes.split(|b| *b == b'\r').next().unwrap_or_default();
    let accepted = first.split(|b| *b == b' ').nth(1) == Some(b"101");
    Some(if accepted {
        Ok(end)
    } else {
        Err("the server didn't switch to WebSocket")
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum Frame {
    Text(String),
    Ping(Vec<u8>),
    Close,
}

/// A frame from a client, which always has to be masked. A mask of zeros is a valid one.
pub fn encode(opcode: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x80 | opcode];
    match payload.len() {
        len @ 0..=125 => frame.push(0x80 | len as u8),
        len @ 126..=0xffff => {
            frame.push(0x80 | 126);
            frame.extend((len as u16).to_be_bytes());
        }
        len => {
            frame.push(0x80 | 127);
            frame.extend((len as u64).to_be_bytes());
        }
    }
    frame.extend([0; 4]);
    frame.extend(payload);
    frame
}

pub fn text(message: &str) -> Vec<u8> {
    encode(1, message.as_bytes())
}

pub fn pong(payload: &[u8]) -> Vec<u8> {
    encode(10, payload)
}

/// Puts frames together from bytes as they arrive.
#[derive(Default)]
pub struct Decoder {
    buffer: Vec<u8>,
    message: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend(bytes);
    }

    /// The next whole message, `None` when more bytes are needed.
    pub fn next(&mut self) -> Result<Option<Frame>, &'static str> {
        loop {
            let Some((first, payload)) = self.frame()? else {
                return Ok(None);
            };
            match first & 0x0f {
                0..=2 => {
                    self.message.extend(payload);
                    if self.message.len() > MAX {
                        return Err("a message is too long");
                    }
                    if first & 0x80 != 0 {
                        let message = std::mem::take(&mut self.message);
                        return String::from_utf8(message)
                            .map(|m| Some(Frame::Text(m)))
                            .map_err(|_| "a message isn't UTF-8");
                    }
                }
                8 => return Ok(Some(Frame::Close)),
                9 => return Ok(Some(Frame::Ping(payload))),
                _ => {}
            }
        }
    }

    fn frame(&mut self) -> Result<Option<(u8, Vec<u8>)>, &'static str> {
        let bytes = &self.buffer;
        let (Some(&first), Some(&second)) = (bytes.first(), bytes.get(1)) else {
            return Ok(None);
        };
        let extra = match second & 0x7f {
            126 => 2,
            127 => 8,
            _ => 0,
        };
        let Some(length) = bytes.get(2..2 + extra) else {
            return Ok(None);
        };
        let length = if extra == 0 {
            u64::from(second & 0x7f)
        } else {
            length
                .iter()
                .fold(0, |sum, byte| sum << 8 | u64::from(*byte))
        };
        if length > MAX as u64 {
            return Err("a frame is too long");
        }
        let masked = second & 0x80 != 0;
        let start = 2 + extra + if masked { 4 } else { 0 };
        let end = start + length as usize;
        if bytes.len() < end {
            return Ok(None);
        }
        let mut payload = bytes[start..end].to_vec();
        if masked {
            let mask = &bytes[start - 4..start];
            payload
                .iter_mut()
                .zip(mask.iter().cycle())
                .for_each(|(byte, mask)| *byte ^= mask);
        }
        self.buffer.drain(..end);
        Ok(Some((first, payload)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_back_what_it_writes_at_every_length() {
        for length in [0, 1, 125, 126, 65_535, 65_536] {
            let message = "x".repeat(length);
            let mut decoder = Decoder::default();
            decoder.push(&text(&message));
            assert_eq!(decoder.next(), Ok(Some(Frame::Text(message))));
            assert_eq!(decoder.next(), Ok(None));
        }
    }

    #[test]
    fn waits_for_the_rest_byte_by_byte() {
        let mut decoder = Decoder::default();
        let frame = text(&"hé".repeat(100));
        for byte in &frame[..frame.len() - 1] {
            decoder.push(&[*byte]);
            assert_eq!(decoder.next(), Ok(None));
        }
        decoder.push(&frame[frame.len() - 1..]);
        assert_eq!(decoder.next(), Ok(Some(Frame::Text("hé".repeat(100)))));
    }

    #[test]
    fn joins_fragments_with_a_ping_in_between() {
        let mut decoder = Decoder::default();
        decoder.push(&[0x01, 2, b'a', b'b', 0x89, 1, b'!', 0x80, 1, b'c']);
        assert_eq!(decoder.next(), Ok(Some(Frame::Ping(b"!".to_vec()))));
        assert_eq!(decoder.next(), Ok(Some(Frame::Text("abc".into()))));
    }

    #[test]
    fn takes_off_a_mask() {
        let mut decoder = Decoder::default();
        decoder.push(&[
            0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58,
        ]);
        assert_eq!(decoder.next(), Ok(Some(Frame::Text("Hello".into()))));
    }

    #[test]
    fn refuses_absurd_lengths() {
        let mut decoder = Decoder::default();
        decoder.push(&[0x81, 127, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        assert!(decoder.next().is_err());
    }

    #[test]
    fn reads_the_handshake() {
        assert_eq!(handshake_end(b"HTTP/1.1 101 Switching"), None);
        assert_eq!(
            handshake_end(b"HTTP/1.1 101 Switching Protocols\r\nA: b\r\n\r\nrest"),
            Some(Ok(42))
        );
        assert!(handshake_end(b"HTTP/1.1 400 Bad\r\n\r\n").unwrap().is_err());
    }
}
