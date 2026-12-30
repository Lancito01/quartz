//! The networking widgets do, built-in ones directly and the others through Quartz: web requests, WebSockets, TCP, UDP and
//! finding things at home. Every address is held against where the widget may go.

use crate::http::{self, Handle};
use quartz_core::remote::{Datagram, Net, Policy, Reach, Request, Response, Socket, parts};
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket},
    time::{Duration, Instant},
};
use windows::Win32::Networking::WinHttp::*;

/// As much of an answer as is taken at once.
const MOST: usize = 4 * 1024 * 1024;
const SOON: Duration = Duration::from_secs(10);
const REFUSED: &str = "it isn't allowed to go there";

pub struct Direct(pub Policy);

fn said(error: impl std::fmt::Display) -> String {
    error.to_string()
}

impl Direct {
    /// Where a name leads, if all of that is allowed.
    fn resolve(&self, host: &str, port: u16) -> Result<SocketAddr, String> {
        let all: Vec<SocketAddr> = (host, port).to_socket_addrs().map_err(said)?.collect();
        if !all.iter().all(|one| self.0.allows(one.ip())) {
            return Err(REFUSED.into());
        }
        let usual = all.iter().find(|one| one.is_ipv4()).or(all.first());
        usual.copied().ok_or_else(|| "no such name".into())
    }

    fn web(
        &self,
        request: &Request,
        patience: Duration,
        upgrade: bool,
    ) -> Result<http::Answer, String> {
        let (secure, name, port, path) = parts(&request.url).ok_or("that's not a web address")?;
        // One for anywhere needs no check for what's on the internet, and then the system's proxy can be asked.
        let address = self.resolve(name, port)?;
        let free =
            self.0 == Policy::ALL && quartz_core::remote::reach(address.ip()) == Reach::Internet;
        let host = http::Host {
            name: if name.contains(':') {
                format!("[{name}]")
            } else {
                name.into()
            },
            port,
            secure,
            strict: true,
        };
        let body = std::str::from_utf8(&request.body).map_err(|_| "a body has to be text")?;
        let method = if request.method.is_empty() {
            "GET"
        } else {
            &request.method
        };
        let what = http::Request {
            method,
            body,
            headers: &request.headers,
            own_certificate: request.own_certificate,
            only: (!free).then_some(self.0),
            upgrade,
            ..http::Request::get(path)
        };
        http::open(&host, &what, patience).map_err(said)
    }
}

struct Web(http::Answer);

// Its handles are WinHTTP's, which any thread can use.
unsafe impl Sync for Web {}
unsafe impl Sync for WebSocket {}

impl Socket for Web {
    fn send(&self, _data: &[u8]) -> Result<(), String> {
        Err("an answer is only read".into())
    }

    /// Waits as long as was said when it was opened.
    fn recv(&self, into: &mut [u8], _patience: Duration) -> Result<usize, String> {
        self.0.read(into).map_err(said)
    }
}

struct WebSocket(Handle);

fn failed(code: u32) -> Result<(), String> {
    match code {
        0 => Ok(()),
        code => Err(format!("the connection failed ({code})")),
    }
}

impl Socket for WebSocket {
    /// Text goes as text, and anything else as bytes.
    fn send(&self, data: &[u8]) -> Result<(), String> {
        let kind = if std::str::from_utf8(data).is_ok() {
            WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE
        } else {
            WINHTTP_WEB_SOCKET_BINARY_MESSAGE_BUFFER_TYPE
        };
        failed(unsafe { WinHttpWebSocketSend(self.0.0, kind, Some(data)) })
    }

    fn recv(&self, into: &mut [u8], _patience: Duration) -> Result<usize, String> {
        let (mut read, mut kind) = (0, WINHTTP_WEB_SOCKET_BUFFER_TYPE::default());
        failed(unsafe {
            WinHttpWebSocketReceive(
                self.0.0,
                into.as_mut_ptr().cast(),
                into.len() as u32,
                &mut read,
                &mut kind,
            )
        })?;
        Ok(if kind == WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE {
            0
        } else {
            read as usize
        })
    }
}

struct Tcp(TcpStream);

impl Socket for Tcp {
    fn send(&self, data: &[u8]) -> Result<(), String> {
        (&self.0).write_all(data).map_err(said)
    }

    fn recv(&self, into: &mut [u8], patience: Duration) -> Result<usize, String> {
        self.0
            .set_read_timeout(Some(patience.max(Duration::from_millis(1))))
            .map_err(said)?;
        (&self.0).read(into).map_err(said)
    }
}

struct Udp {
    socket: UdpSocket,
    may: Policy,
}

impl Datagram for Udp {
    fn send_to(&self, data: &[u8], to: &str) -> Result<(), String> {
        let (host, port) = to.rsplit_once(':').ok_or("it takes address:port")?;
        let to = Direct(self.may).resolve(host, port.parse().map_err(said)?)?;
        self.socket.send_to(data, to).map(drop).map_err(said)
    }

    fn recv_from(
        &self,
        into: &mut [u8],
        patience: Duration,
    ) -> Result<Option<(usize, String)>, String> {
        let until = Instant::now() + patience;
        loop {
            let left = until
                .saturating_duration_since(Instant::now())
                .max(Duration::from_millis(1));
            self.socket.set_read_timeout(Some(left)).map_err(said)?;
            match self.socket.recv_from(into) {
                Ok((length, from)) if self.may.allows(from.ip()) => {
                    return Ok(Some((length, from.to_string())));
                }
                Ok(_) => {}
                Err(_) => return Ok(None),
            }
            if Instant::now() >= until {
                return Ok(None);
            }
        }
    }
}

/// Asks the network who offers a service, the way Bonjour does. Only what's at home hears it.
fn mdns(service: &str, patience: Duration) -> Result<Vec<String>, String> {
    // A question for its name, to be answered to us alone.
    let mut question = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in service.split('.') {
        let length = u8::try_from(label.len())
            .ok()
            .filter(|length| (1..64).contains(length));
        question.push(length.ok_or("that's not a service")?);
        question.extend_from_slice(label.as_bytes());
    }
    question.extend_from_slice(&[0, 0, 12, 0x80, 1]);
    let first = service
        .split('.')
        .next()
        .unwrap_or_default()
        .as_bytes()
        .to_vec();
    // With several networks, the one Windows would pick may be the wrong one.
    let local = |to: &str| {
        let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
        socket.connect(to).ok()?;
        Some(socket.local_addr().ok()?.ip())
    };
    let mut from = vec![IpAddr::V4(Ipv4Addr::UNSPECIFIED)];
    from.extend(
        ["192.168.0.1:9", "10.0.0.1:9"]
            .iter()
            .filter_map(|to| local(to)),
    );
    let sockets: Vec<_> = from
        .into_iter()
        .filter_map(|ip| {
            let socket = UdpSocket::bind(SocketAddr::new(ip, 0)).ok()?;
            socket.send_to(&question, "224.0.0.251:5353").ok()?;
            socket
                .set_read_timeout(Some(Duration::from_millis(200)))
                .ok()?;
            Some(socket)
        })
        .collect();
    let mut until = Instant::now() + patience;
    let mut all = Vec::new();
    let mut answer = [0u8; 2048];
    while Instant::now() < until && !sockets.is_empty() {
        for socket in &sockets {
            if let Ok((length, by)) = socket.recv_from(&mut answer)
                && answer[..length]
                    .windows(first.len())
                    .any(|name| name == first)
                && answer.get(2).is_some_and(|flags| flags & 0x80 != 0)
                && !all.contains(&by.ip().to_string())
            {
                all.push(by.ip().to_string());
                // Others that answer do so about now.
                until = until.min(Instant::now() + Duration::from_millis(300));
            }
        }
    }
    Ok(all)
}

impl Net for Direct {
    fn http(&self, request: &Request) -> Result<Response, String> {
        let answer = self.web(request, SOON, false)?;
        let (mut body, mut part) = (Vec::new(), [0u8; 4096]);
        while body.len() < MOST {
            let read = answer.read(&mut part).map_err(said)?;
            if read == 0 {
                break;
            }
            body.extend_from_slice(&part[..read]);
        }
        Ok(Response {
            status: answer.status,
            body,
        })
    }

    fn open(
        &self,
        request: &Request,
        patience: Duration,
    ) -> Result<(u32, Box<dyn Socket>), String> {
        let answer = self.web(request, patience, false)?;
        Ok((answer.status, Box::new(Web(answer))))
    }

    fn websocket(&self, request: &Request, patience: Duration) -> Result<Box<dyn Socket>, String> {
        let answer = self.web(request, patience, true)?;
        if answer.status != 101 {
            return Err(format!("the server answered with {}", answer.status));
        }
        let socket = unsafe { WinHttpWebSocketCompleteUpgrade(answer.request.0, None) };
        Ok(Box::new(WebSocket(Handle::new(socket).map_err(said)?)))
    }

    fn tcp(&self, host: &str, port: u16) -> Result<Box<dyn Socket>, String> {
        let to = self.resolve(host, port)?;
        let stream = TcpStream::connect_timeout(&to, SOON).map_err(said)?;
        stream.set_write_timeout(Some(SOON)).map_err(said)?;
        Ok(Box::new(Tcp(stream)))
    }

    fn udp(&self) -> Result<Box<dyn Datagram>, String> {
        if !self.0.any() {
            return Err(REFUSED.into());
        }
        let socket = UdpSocket::bind("0.0.0.0:0").map_err(said)?;
        Ok(Box::new(Udp {
            socket,
            may: self.0,
        }))
    }

    fn mdns(&self, service: &str, patience: Duration) -> Result<Vec<String>, String> {
        if !self.0.home {
            return Err(REFUSED.into());
        }
        mdns(service, patience.min(SOON))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    const HERE: Policy = Policy {
        home: false,
        internet: false,
        here: true,
    };

    /// A server on this PC that takes one caller, and says what it heard.
    fn server(answer: &'static str) -> (u16, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        listener.set_nonblocking(true).unwrap();
        let heard = std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until {
                if let Ok((mut stream, _)) = listener.accept() {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(1)))
                        .unwrap();
                    let mut all = [0; 2048];
                    let length = stream.read(&mut all).unwrap_or(0);
                    _ = stream.write_all(answer.as_bytes());
                    return String::from_utf8_lossy(&all[..length]).into_owned();
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            String::new()
        });
        (port, heard)
    }

    #[test]
    fn a_web_request_gets_its_answer() {
        let (port, heard) = server("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi");
        let got = Direct(HERE)
            .http(&Request::get(format!("http://127.0.0.1:{port}/a")))
            .unwrap();
        assert_eq!((got.status, &got.body[..]), (200, &b"hi"[..]));
        assert!(heard.join().unwrap().starts_with("GET /a HTTP/1.1"));
    }

    /// The check that's made on the connection itself, for a name that says one thing and leads another way.
    #[test]
    fn nothing_is_sent_where_it_may_not_go() {
        let (port, heard) = server("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        let host = http::Host {
            name: "127.0.0.1".into(),
            port,
            secure: false,
            strict: true,
        };
        let what = http::Request {
            only: Some(Policy::default()),
            ..http::Request::get("/secret")
        };
        assert!(http::open(&host, &what, SOON).is_err());
        assert_eq!(heard.join().unwrap(), "");
        assert!(Direct(Policy::default()).tcp("127.0.0.1", port).is_err());
    }
}
