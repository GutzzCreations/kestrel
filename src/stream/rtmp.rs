//! Publishing over RTMP and RTMPS.

use super::amf::{self, Value, object};
use schannel::{schannel_cred::SchannelCred, tls_stream};
use std::{
    collections::HashMap,
    fmt,
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

/// How long a server may take to answer.
const PATIENCE: Duration = Duration::from_secs(10);
/// Messages go out in pieces of this size.
const CHUNK: usize = 4096;
/// No server sends anything near this long, so a longer message means nonsense.
const LONGEST: usize = 16 << 20;

pub const AUDIO: u8 = 8;
pub const VIDEO: u8 = 9;
pub const DATA: u8 = 18;
const COMMAND: u8 = 20;

#[derive(Debug)]
pub enum Error {
    /// The address makes no sense.
    Address(String),
    Lookup(String),
    Unreachable(io::Error),
    Insecure(io::Error),
    /// The server said no, with its reason.
    Refused(String),
    Lost(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Address(a) => write!(f, "{a} is not a streaming address. It should begin with rtmp:// or rtmps://"),
            Self::Lookup(host) => write!(f, "{host} was not found. Check the internet connection"),
            Self::Unreachable(_) => write!(f, "The server does not answer"),
            Self::Insecure(_) => write!(f, "No secure connection to the server was possible"),
            Self::Refused(why) if why.is_empty() => write!(f, "The server turned the stream down. Check the stream key"),
            Self::Refused(why) => write!(f, "The server turned the stream down: {why}"),
            Self::Lost(_) => write!(f, "The connection to the server was lost"),
        }
    }
}

impl Error {
    /// Whether trying again later could help.
    pub fn is_temporary(&self) -> bool {
        !matches!(self, Self::Address(_) | Self::Refused(_))
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Lost(e)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum Network {
    #[default]
    Any,
    V4,
    V6,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Address {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    pub app: String,
}

impl Address {
    pub fn parse(url: &str) -> Result<Self, Error> {
        let bad = || Error::Address(if url.trim().is_empty() { "An empty address".into() } else { url.trim().into() });
        let (scheme, rest) = url.trim().split_once("://").ok_or_else(bad)?;
        let secure = match scheme.to_ascii_lowercase().as_str() {
            "rtmp" => false,
            "rtmps" => true,
            _ => return Err(bad()),
        };
        let (place, app) = rest.split_once('/').unwrap_or((rest, ""));
        // The colons of an IPv6 address sit in brackets.
        let split = place.rfind(':').filter(|i| !place[*i..].contains(']'));
        let (host, port) = match split {
            Some(i) => (&place[..i], place[i + 1..].parse().map_err(|_| bad())?),
            None => (place, if secure { 443 } else { 1935 }),
        };
        let host = host.trim_start_matches('[').trim_end_matches(']');
        if host.is_empty() || host.contains(char::is_whitespace) || host.contains('@') {
            return Err(bad());
        }
        Ok(Self { secure, host: host.into(), port, app: app.trim_end_matches('/').into() })
    }

    fn url(&self) -> String {
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        format!("rtmp{}://{host}:{}/{}", if self.secure { "s" } else { "" }, self.port, self.app)
    }

    fn open(&self, network: Network) -> Result<TcpStream, Error> {
        let all = (self.host.as_str(), self.port).to_socket_addrs().map_err(|_| Error::Lookup(self.host.clone()))?;
        let fits = |a: &SocketAddr| match network {
            Network::Any => true,
            Network::V4 => a.is_ipv4(),
            Network::V6 => a.is_ipv6(),
        };
        let mut last = io::Error::from(io::ErrorKind::AddrNotAvailable);
        for a in all.filter(fits).take(4) {
            match TcpStream::connect_timeout(&a, PATIENCE / 2) {
                Ok(s) => return Ok(s),
                Err(e) => last = e,
            }
        }
        Err(Error::Unreachable(last))
    }
}

enum Link {
    Plain(TcpStream),
    Secure(Box<tls_stream::TlsStream<TcpStream>>),
}

impl Link {
    fn open(a: &Address, network: Network) -> Result<Self, Error> {
        let s = a.open(network)?;
        s.set_read_timeout(Some(PATIENCE))?;
        s.set_write_timeout(Some(PATIENCE))?;
        s.set_nodelay(true)?;
        if !a.secure {
            return Ok(Self::Plain(s));
        }
        // Windows checks the certificate, with its own list of authorities.
        let cred = SchannelCred::builder().acquire(schannel::schannel_cred::Direction::Outbound);
        let cred = cred.map_err(Error::Insecure)?;
        match tls_stream::Builder::new().domain(&a.host).connect(cred, s) {
            Ok(t) => Ok(Self::Secure(Box::new(t))),
            Err(schannel::tls_stream::HandshakeError::Failure(e)) => Err(Error::Insecure(e)),
            Err(schannel::tls_stream::HandshakeError::Interrupted(_)) => {
                Err(Error::Insecure(io::ErrorKind::TimedOut.into()))
            }
        }
    }

    fn socket(&self) -> &TcpStream {
        match self {
            Self::Plain(s) => s,
            Self::Secure(s) => s.get_ref(),
        }
    }
}

impl Read for Link {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.read(b),
            Self::Secure(s) => s.read(b),
        }
    }
}

impl Write for Link {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(s) => s.write(b),
            Self::Secure(s) => s.write(b),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(s) => s.flush(),
            Self::Secure(s) => s.flush(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub kind: u8,
    pub stream: u32,
    pub time: u32,
    pub data: Vec<u8>,
}

/// Cuts a message into chunks.
pub fn write_chunks(out: &mut Vec<u8>, channel: u8, kind: u8, stream: u32, time: u32, data: &[u8], size: usize) {
    let long = time >= 0xff_ffff;
    out.push(channel);
    out.extend(&time.min(0xff_ffff).to_be_bytes()[1..]);
    out.extend(&(data.len() as u32).to_be_bytes()[1..]);
    out.push(kind);
    out.extend(stream.to_le_bytes());
    if long {
        out.extend(time.to_be_bytes());
    }
    for (i, piece) in data.chunks(size).enumerate() {
        if i > 0 {
            out.push(0xc0 | channel);
            if long {
                out.extend(time.to_be_bytes());
            }
        }
        out.extend(piece);
    }
}

#[derive(Default, Clone)]
struct Channel {
    time: u32,
    delta: u32,
    long: bool,
    len: usize,
    kind: u8,
    stream: u32,
    data: Vec<u8>,
}

/// Puts messages back together from whatever bytes have arrived so far.
pub struct Reader {
    buffer: Vec<u8>,
    chunk: usize,
    channels: HashMap<u32, Channel>,
}

impl Default for Reader {
    fn default() -> Self {
        Self { buffer: Vec::new(), chunk: 128, channels: HashMap::new() }
    }
}

impl Reader {
    pub fn feed(&mut self, data: &[u8]) {
        self.buffer.extend_from_slice(data);
    }

    /// The next complete message, if there is one.
    pub fn next(&mut self) -> io::Result<Option<Message>> {
        loop {
            let Some((used, message)) = self.chunk()? else { return Ok(None) };
            self.buffer.drain(..used);
            if let Some(m) = message {
                if m.kind == 1 && m.data.len() >= 4 {
                    let size = u32::from_be_bytes(m.data[..4].try_into().unwrap()) as usize & 0x7fff_ffff;
                    self.chunk = size.clamp(1, LONGEST);
                }
                return Ok(Some(m));
            }
        }
    }

    /// Reads one chunk. Changes nothing unless all of it is there.
    #[allow(clippy::type_complexity)]
    fn chunk(&mut self) -> io::Result<Option<(usize, Option<Message>)>> {
        let b = &self.buffer;
        let number = |at: usize, n: usize| -> Option<u32> {
            Some(b.get(at..at + n)?.iter().fold(0, |v, x| v << 8 | *x as u32))
        };
        let Some(first) = b.first() else { return Ok(None) };
        let (id, mut at) = match first & 0x3f {
            0 => match number(1, 1) {
                Some(n) => (n + 64, 2),
                None => return Ok(None),
            },
            1 => match (number(1, 1), number(2, 1)) {
                (Some(low), Some(high)) => (high * 256 + low + 64, 3),
                _ => return Ok(None),
            },
            n => (n as u32, 1),
        };
        let form = first >> 6;
        let mut c = self.channels.get(&id).cloned().unwrap_or_default();
        let fresh = c.data.is_empty();
        if form <= 2 {
            let Some(t) = number(at, 3) else { return Ok(None) };
            at += 3;
            c.long = t == 0xff_ffff;
            c.delta = t;
        }
        if form <= 1 {
            let (Some(len), Some(kind)) = (number(at, 3), number(at + 3, 1)) else { return Ok(None) };
            (c.len, c.kind) = (len as usize, kind as u8);
            at += 4;
        }
        if form == 0 {
            let Some(s) = number(at, 4) else { return Ok(None) };
            c.stream = s.swap_bytes();
            at += 4;
        }
        if c.long {
            let Some(t) = number(at, 4) else { return Ok(None) };
            c.delta = t;
            at += 4;
        }
        if c.len > LONGEST {
            return Err(io::Error::other("The server sent nonsense"));
        }
        let n = (c.len - c.data.len().min(c.len)).min(self.chunk);
        let Some(piece) = b.get(at..at + n) else { return Ok(None) };
        if fresh {
            c.time = if form == 0 { c.delta } else { c.time.wrapping_add(c.delta) };
        }
        c.data.extend_from_slice(piece);
        let done = c.data.len() >= c.len;
        let message = done.then(|| Message { kind: c.kind, stream: c.stream, time: c.time, data: std::mem::take(&mut c.data) });
        self.channels.insert(id, c);
        Ok(Some((at + n, message)))
    }
}

/// A connection that is ready for pictures and sound.
pub struct Publisher {
    link: Link,
    reader: Reader,
    out: Vec<u8>,
    stream: u32,
    received: u64,
    acknowledged: u64,
    /// The server wants word after this many bytes.
    window: u64,
    key: String,
}

impl Publisher {
    pub fn connect(url: &str, key: &str, network: Network, hevc: bool) -> Result<Self, Error> {
        let mut p = Self::reach(url, key, network, hevc)?;
        p.publish()?;
        Ok(p)
    }

    /// Up to the point where the server knows us, but nothing about the stream.
    fn reach(url: &str, key: &str, network: Network, hevc: bool) -> Result<Self, Error> {
        let a = Address::parse(url)?;
        let mut p = Self {
            link: Link::open(&a, network)?,
            reader: Reader::default(),
            out: Vec::new(),
            stream: 0,
            received: 0,
            acknowledged: 0,
            window: u64::MAX,
            key: key.trim().to_string(),
        };
        p.shake_hands()?;
        let mut chunk = Vec::new();
        write_chunks(&mut chunk, 2, 1, 0, 0, &(CHUNK as u32).to_be_bytes(), CHUNK);
        p.out.extend(chunk);
        let mut about = vec![
            ("app", a.app.as_str().into()),
            ("type", "nonprivate".into()),
            ("flashVer", "FMLE/3.0 (compatible; Kestrel)".into()),
            ("tcUrl", a.url().as_str().into()),
        ];
        if hevc {
            // Says that HEVC follows, as Enhanced RTMP asks for.
            about.push(("videoFourCcInfoMap", object([("hvc1", 2.0.into())])));
        }
        p.command(0, &["connect".into(), 1.0.into(), object(about)]);
        p.flush()?;
        p.answer(1.0)?;
        Ok(p)
    }

    fn publish(&mut self) -> Result<(), Error> {
        let p = self;
        let key = p.key.clone();
        p.command(0, &["releaseStream".into(), 2.0.into(), Value::Null, key.as_str().into()]);
        p.command(0, &["FCPublish".into(), 3.0.into(), Value::Null, key.as_str().into()]);
        p.command(0, &["createStream".into(), 4.0.into(), Value::Null]);
        p.flush()?;
        p.stream = p.answer(4.0)?.get(3).and_then(Value::number).unwrap_or(1.0) as u32;
        p.command(p.stream, &["publish".into(), 5.0.into(), Value::Null, key.as_str().into(), "live".into()]);
        p.flush()?;
        p.await_start()
    }

    fn shake_hands(&mut self) -> Result<(), Error> {
        let mut hello = [0u8; 1537];
        hello[0] = 3;
        // Only has to look random.
        let mut seed = crate::engine::clock::now() as u32 ^ 0x9e37_79b9;
        for b in &mut hello[9..] {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *b = (seed >> 24) as u8;
        }
        self.link.write_all(&hello)?;
        self.link.flush()?;
        let mut reply = [0u8; 1537];
        self.link.read_exact(&mut reply)?;
        if reply[0] != 3 {
            return Err(Error::Refused("it does not speak RTMP".into()));
        }
        self.link.write_all(&reply[1..])?;
        self.link.flush()?;
        let mut echo = [0u8; 1536];
        self.link.read_exact(&mut echo)?;
        Ok(())
    }

    fn command(&mut self, stream: u32, values: &[Value]) {
        write_chunks(&mut self.out, 3, COMMAND, stream, 0, &amf::encode(values), CHUNK);
    }

    fn flush(&mut self) -> Result<(), Error> {
        self.link.write_all(&self.out)?;
        self.out.clear();
        self.link.flush()?;
        Ok(())
    }

    /// Waits for a message and deals with housekeeping on the way.
    fn wait(&mut self, until: Instant) -> Result<Vec<Value>, Error> {
        loop {
            while let Some(m) = self.reader.next()? {
                if let Some(c) = self.handle(m)? {
                    return Ok(c);
                }
            }
            if Instant::now() > until {
                return Err(Error::Unreachable(io::ErrorKind::TimedOut.into()));
            }
            let mut b = [0u8; 4096];
            let n = match self.link.read(&mut b) {
                Ok(n) => n,
                Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => {
                    return Err(Error::Unreachable(e));
                }
                Err(e) => return Err(e.into()),
            };
            if n == 0 {
                // Services hang up without a word when they do not know the key.
                return Err(if self.stream > 0 { Error::Refused(String::new()) } else { io::Error::from(io::ErrorKind::UnexpectedEof).into() });
            }
            self.take(&b[..n]);
        }
    }

    fn take(&mut self, data: &[u8]) {
        self.received += data.len() as u64;
        self.reader.feed(data);
    }

    /// The reply to command number `id`.
    fn answer(&mut self, id: f64) -> Result<Vec<Value>, Error> {
        let until = Instant::now() + PATIENCE;
        loop {
            let c = self.wait(until)?;
            if c.get(1).and_then(Value::number) != Some(id) {
                continue;
            }
            match c[0].text() {
                Some("_result") => return Ok(c),
                Some("_error") => return Err(self.refusal(&c)),
                _ => {}
            }
        }
    }

    fn await_start(&mut self) -> Result<(), Error> {
        let until = Instant::now() + PATIENCE;
        loop {
            let c = self.wait(until)?;
            if c[0].text() == Some("onStatus") {
                let about = c.last().unwrap();
                match (about.get("level").and_then(Value::text), about.get("code").and_then(Value::text)) {
                    (_, Some("NetStream.Publish.Start")) => return Ok(()),
                    (Some("error"), _) => return Err(self.refusal(&c)),
                    _ => {}
                }
            }
        }
    }

    /// The server's words, without the key they may contain.
    fn refusal(&self, c: &[Value]) -> Error {
        let about = c.last().unwrap();
        let why = about.get("description").or(about.get("code")).and_then(Value::text).unwrap_or("");
        let why = if self.key.is_empty() { why.to_string() } else { why.replace(&self.key, "(key)") };
        Error::Refused(why.trim().chars().filter(|c| !c.is_control()).take(200).collect())
    }

    /// Deals with one message. Commands are returned.
    fn handle(&mut self, m: Message) -> Result<Option<Vec<Value>>, Error> {
        let number = |at: usize| m.data.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()));
        match m.kind {
            5 => {
                self.window = number(0).unwrap_or(0).max(1024) as u64;
                write_chunks(&mut self.out, 2, 5, 0, 0, &2_500_000u32.to_be_bytes(), CHUNK);
                self.flush()?;
            }
            // A ping wants its own number back.
            4 if m.data.starts_with(&[0, 6]) && m.data.len() >= 6 => {
                let mut pong = vec![0, 7];
                pong.extend(&m.data[2..6]);
                write_chunks(&mut self.out, 2, 4, 0, 0, &pong, CHUNK);
                self.flush()?;
            }
            COMMAND | 17 => {
                // Kind 17 has a leading byte before the same content.
                let c = amf::decode(&m.data[(m.kind == 17 && m.data.first() == Some(&0)) as usize..]);
                return Ok((!c.is_empty()).then_some(c));
            }
            _ => {}
        }
        Ok(None)
    }

    /// Sends one message. Returns once Windows has taken all of it.
    pub fn send(&mut self, kind: u8, time: u32, data: &[u8]) -> Result<(), Error> {
        let channel = if kind == AUDIO { 4 } else { 6 };
        write_chunks(&mut self.out, channel, kind, self.stream, time, data, CHUNK);
        self.flush()
    }

    /// Reads what the server had to say in the meantime, without waiting.
    pub fn listen(&mut self) -> Result<(), Error> {
        self.link.socket().set_nonblocking(true)?;
        let mut b = [0u8; 4096];
        let result = loop {
            match self.link.read(&mut b) {
                Ok(0) => break Err(io::Error::from(io::ErrorKind::UnexpectedEof)),
                Ok(n) => self.take(&b[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break Ok(()),
                Err(e) => break Err(e),
            }
        };
        self.link.socket().set_nonblocking(false)?;
        while let Some(m) = self.reader.next()? {
            if let Some(c) = self.handle(m)?
                && c[0].text() == Some("onStatus")
                && c.last().unwrap().get("level").and_then(Value::text) == Some("error")
            {
                return Err(self.refusal(&c));
            }
        }
        result?;
        if self.received - self.acknowledged > self.window / 2 {
            self.acknowledged = self.received;
            write_chunks(&mut self.out, 2, 3, 0, 0, &(self.received as u32).to_be_bytes(), CHUNK);
            self.flush()?;
        }
        Ok(())
    }

    /// Says goodbye, so viewers see the end right away.
    pub fn close(mut self) {
        let key = std::mem::take(&mut self.key);
        self.command(0, &["FCUnpublish".into(), 6.0.into(), Value::Null, key.as_str().into()]);
        self.command(0, &["deleteStream".into(), 7.0.into(), Value::Null, (self.stream as f64).into()]);
        let _ = self.flush();
        if let Link::Secure(s) = &mut self.link {
            let _ = s.shutdown();
        }
        let _ = self.link.socket().shutdown(std::net::Shutdown::Write);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let a = Address::parse(" rtmps://live.example.com/app/ ").unwrap();
        assert_eq!((a.secure, a.host.as_str(), a.port, a.app.as_str()), (true, "live.example.com", 443, "app"));
        let a = Address::parse("RTMP://[::1]:1936/live/two?x=1").unwrap();
        assert_eq!((a.host.as_str(), a.port, a.app.as_str()), ("::1", 1936, "live/two?x=1"));
        assert_eq!(a.url(), "rtmp://[::1]:1936/live/two?x=1");
        assert_eq!(Address::parse("rtmp://h/a").unwrap().port, 1935);
        for bad in ["", "http://x/y", "rtmp://", "rtmp://a b/c", "rtmp://h:99999/a", "live.example.com/app"] {
            assert!(Address::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn messages_survive_chunking_however_they_arrive() {
        let long = Message { kind: VIDEO, stream: 1, time: 0x0123_4567, data: (0..10_000).map(|i| i as u8).collect() };
        let short = Message { kind: AUDIO, stream: 1, time: 40, data: vec![7; 5] };
        let mut wire = Vec::new();
        write_chunks(&mut wire, 6, long.kind, 1, long.time, &long.data, 128);
        write_chunks(&mut wire, 4, short.kind, 1, short.time, &short.data, 128);
        write_chunks(&mut wire, 4, short.kind, 1, short.time, &[], 128);
        for step in [1, 7, 1000, wire.len()] {
            let (mut r, mut got) = (Reader::default(), Vec::new());
            for part in wire.chunks(step) {
                r.feed(part);
                while let Some(m) = r.next().unwrap() {
                    got.push(m);
                }
            }
            assert_eq!(got, [long.clone(), short.clone(), Message { data: vec![], ..short.clone() }]);
        }
    }

    /// Greets the real services, without a key or a stream. Needs the internet.
    #[test]
    #[ignore]
    fn real_servers_answer() {
        use crate::model::Service;
        let all: Vec<_> = Service::ALL.into_iter().filter(|s| !s.info().url.is_empty()).collect();
        let ask = |s: Service| std::thread::spawn(move || (s, Publisher::reach(s.info().url, "", Network::Any, s.info().hevc).map(|_| ())));
        let bad: Vec<_> = all.into_iter().map(ask).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).inspect(|r| println!("{r:?}")).filter(|r| r.1.is_err()).collect();
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn short_headers_build_on_the_ones_before() {
        // The same channel: a full header, then a time step with a new length, then only a step, then nothing.
        let mut wire = vec![3, 0, 0, 100, 0, 0, 2, 9, 1, 0, 0, 0, 1, 2];
        wire.extend([0x43, 0, 0, 20, 0, 0, 1, 8, 3]);
        wire.extend([0x83, 0, 0, 5, 4]);
        wire.extend([0xc3, 5]);
        let mut r = Reader::default();
        r.feed(&wire);
        let all: Vec<_> = std::iter::from_fn(|| r.next().unwrap()).map(|m| (m.kind, m.stream, m.time, m.data)).collect();
        assert_eq!(all, [(9, 1, 100, vec![1, 2]), (8, 1, 120, vec![3]), (8, 1, 125, vec![4]), (8, 1, 130, vec![5])]);
    }
}
