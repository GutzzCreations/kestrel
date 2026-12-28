//! A tiny RTMP server for tests: takes one stream after another and keeps what it got.

use super::{
    amf::{self, Value, object},
    rtmp::{Message, Reader, write_chunks},
};
use parking_lot::Mutex;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub struct Rules {
    /// Turns down every other key.
    pub key: Option<String>,
    /// Hangs up on the first visitor after this many messages.
    pub hang_up: Option<usize>,
    /// Reads no faster than this, in bytes per second, for the first seconds.
    pub slow: Option<(usize, Duration)>,
}

#[derive(Default, Debug)]
pub struct Visit {
    pub app: String,
    pub messages: Vec<Message>,
    pub goodbye: bool,
}

pub struct Server {
    pub url: String,
    pub visits: Arc<Mutex<Vec<Visit>>>,
}

impl Server {
    pub fn start(rules: Rules) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("rtmp://127.0.0.1:{}/live", listener.local_addr().unwrap().port());
        let visits = Arc::new(Mutex::new(Vec::new()));
        let v = visits.clone();
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                v.lock().push(Visit::default());
                let first = v.lock().len() == 1;
                let _ = serve(s, &rules, first, &v);
            }
        });
        Self { url, visits }
    }
}

fn serve(mut s: TcpStream, rules: &Rules, first: bool, visits: &Mutex<Vec<Visit>>) -> std::io::Result<()> {
    let mut hello = [0u8; 1537];
    s.read_exact(&mut hello)?;
    s.write_all(&[&[3][..], &[9; 1536], &hello[1..]].concat())?;
    let mut echo = [0u8; 1536];
    s.read_exact(&mut echo)?;
    assert_eq!(echo, [9; 1536]);
    let (mut r, mut b, begun, mut total) = (Reader::default(), vec![0u8; 16_384], Instant::now(), 0usize);
    let reply = |s: &mut TcpStream, stream, v: &[Value]| {
        let mut out = Vec::new();
        write_chunks(&mut out, 3, 20, stream, 0, &amf::encode(v), 128);
        s.write_all(&out)
    };
    loop {
        if let Some((rate, time)) = rules.slow
            && begun.elapsed() < time
        {
            let ahead = total as f64 / rate as f64 - begun.elapsed().as_secs_f64();
            std::thread::sleep(Duration::from_secs_f64(ahead.clamp(0.0, 0.2)));
        }
        let n = s.read(&mut b)?;
        if n == 0 {
            return Ok(());
        }
        total += n;
        r.feed(&b[..n]);
        while let Some(m) = r.next()? {
            if m.kind != 20 {
                let mut v = visits.lock();
                let v = v.last_mut().unwrap();
                v.messages.push(m);
                if first && rules.hang_up == Some(v.messages.len()) {
                    return Ok(());
                }
                continue;
            }
            let c = amf::decode(&m.data);
            let id = c[1].clone();
            match c[0].text().unwrap() {
                "connect" => {
                    visits.lock().last_mut().unwrap().app = c[2].get("app").unwrap().text().unwrap().into();
                    let mut out = Vec::new();
                    write_chunks(&mut out, 2, 5, 0, 0, &2_500_000u32.to_be_bytes(), 128);
                    write_chunks(&mut out, 2, 1, 0, 0, &128u32.to_be_bytes(), 128);
                    write_chunks(&mut out, 2, 4, 0, 0, &[0, 6, 1, 2, 3, 4], 128);
                    s.write_all(&out)?;
                    reply(&mut s, 0, &["_result".into(), id, Value::Null, object([("level", "status".into())])])?;
                }
                "createStream" => reply(&mut s, 0, &["_result".into(), id, Value::Null, 1.0.into()])?,
                "publish" => {
                    assert_eq!(m.stream, 1);
                    let good = rules.key.as_deref().is_none_or(|k| c[3].text() == Some(k));
                    let words = format!("unknown name {}", c[3].text().unwrap());
                    let about = if good {
                        object([("level", "status".into()), ("code", "NetStream.Publish.Start".into())])
                    } else {
                        object([
                            ("level", "error".into()),
                            ("code", "NetStream.Publish.BadName".into()),
                            ("description", words.as_str().into()),
                        ])
                    };
                    reply(&mut s, 1, &["onStatus".into(), 0.0.into(), Value::Null, about])?;
                }
                "deleteStream" => visits.lock().last_mut().unwrap().goodbye = true,
                _ => {}
            }
        }
    }
}
