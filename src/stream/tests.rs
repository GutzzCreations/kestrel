use super::{
    server::{Rules, Server},
    *,
};
use crate::model::Fps;

fn config(url: &str) -> Config {
    Config {
        url: url.into(),
        key: "test-key".into(),
        network: Network::Any,
        video: VideoSettings { quality: crate::model::Quality::Custom, custom_kbps: 4000, ..Default::default() },
        audio: Some(AudioTrack { name: "Mix".into(), bitrate: 160_000, rate: 48_000 }),
        delay: 0,
        retries: 3,
        retry_wait: Duration::from_millis(100),
        adapt: true,
    }
}

/// Feeds a stream in real time: I P B B, 60 frames a second, a keyframe every half second or when
/// asked for. Returns the number of frames.
fn feed(s: &Streamer, seconds: f32, size: usize) -> u64 {
    let (fps, base) = (Fps::new(60, 1), clock::now());
    let total = (seconds * 60.0) as u64;
    let (mut audio, mut since_key) = (0, 0);
    for n in 0..total {
        let key = since_key >= 30 || n == 0 || since_key > 2 && s.progress.want_key.swap(false, Relaxed);
        since_key = if key { 1 } else { since_key + 1 };
        // Reference frames have a nonzero second digit in their type, the others do not.
        let kind = if key { 0x65 } else if n % 3 == 1 { 0x41 } else { 0x01 };
        let mut data = if key { vec![0, 0, 1, 0x67, 100, 0, 51, 0, 0, 1, 0x68, 1] } else { vec![] };
        data.extend([0, 0, 1, kind]);
        data.resize(data.len() + size, n as u8 | 1);
        let dts = base + fps.frame_time(n);
        s.push(Packet::Video { data: Arc::new(data), pts: dts + fps.frame_time(2), dts, key });
        while base + crate::audio::to_ticks(audio * 1024) <= dts {
            let pts = base + crate::audio::to_ticks(audio * 1024);
            s.push(Packet::Audio { track: 0, data: [audio as u8; 200][..].into(), pts });
            audio += 1;
        }
        let ahead = base + fps.frame_time(n + 1) - clock::now();
        std::thread::sleep(Duration::from_nanos(ahead.max(0) as u64 * 100));
    }
    total
}

fn wait(s: &Streamer, what: impl Fn(&Status) -> bool) {
    let until = Instant::now() + Duration::from_secs(8);
    while !what(&s.progress.status.lock()) {
        assert!(Instant::now() < until, "still {:?}", s.progress.status.lock());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_stream_arrives_complete_and_in_order() {
    let server = Server::start(Rules { key: Some("test-key".into()), ..Default::default() });
    let s = Streamer::start(config(&server.url));
    wait(&s, |s| *s == Status::Live);
    let frames = feed(&s, 1.0, 9000);
    s.stop(false);
    wait(&s, |s| *s == Status::Ended(None));
    std::thread::sleep(Duration::from_millis(50));
    let v = &server.visits.lock()[0];
    assert!(v.goodbye);
    assert_eq!(v.app, "live");
    let of = |kind: u8| v.messages.iter().filter(move |m| m.kind == kind).collect::<Vec<_>>();
    let about = amf::decode(&of(DATA)[0].data);
    assert_eq!(about[2].get("width").unwrap().number(), Some(1920.0));
    let video = of(VIDEO);
    assert_eq!(video[0].data[..5], [0x17, 0, 0, 0, 0]);
    assert_eq!(video[0].data[5], 1, "a decoder record");
    let pictures = &video[1..];
    assert_eq!(pictures.len() as u64, frames);
    assert_eq!(pictures[0].data[..5], [0x17, 1, 0, 0, 33]);
    assert_eq!(pictures[1].data[0], 0x27);
    // Four length bytes, then the picture without its start code.
    assert_eq!(u32::from_be_bytes(pictures[1].data[5..9].try_into().unwrap()), 9001);
    let audio = of(AUDIO);
    assert_eq!(audio[0].data, [0xaf, 0, 0x11, 0x90]);
    assert!(audio.len() >= 45, "{}", audio.len());
    for kind in [&video, &audio] {
        assert!(kind.windows(2).all(|w| w[0].time <= w[1].time));
    }
    let sent: Vec<u32> = v.messages.iter().filter(|m| m.kind != DATA).skip(2).map(|m| m.time).collect();
    assert!(sent.windows(2).all(|w| w[0] <= w[1]), "sound and picture go out in order: {sent:?}");
    assert_eq!(pictures.last().unwrap().time, 983);
    assert_eq!(s.progress.dropped.load(Relaxed), 0);
}

#[test]
fn a_wrong_key_is_explained_without_showing_it() {
    let server = Server::start(Rules { key: Some("right".into()), ..Default::default() });
    let s = Streamer::start(Config { retries: 0, ..config(&server.url) });
    wait(&s, |s| matches!(s, Status::Ended(Some(_))));
    let Status::Ended(Some(why)) = s.progress.status.lock().clone() else { panic!() };
    assert!(why.contains("unknown name (key)") && !why.contains("test-key"), "{why}");
}

#[test]
fn a_lost_connection_comes_back() {
    let server = Server::start(Rules { hang_up: Some(40), ..Default::default() });
    let s = Streamer::start(config(&server.url));
    wait(&s, |s| *s == Status::Live);
    feed(&s, 1.5, 3000);
    s.stop(false);
    wait(&s, |s| *s == Status::Ended(None));
    let v = server.visits.lock();
    assert_eq!(v.len(), 2);
    let video: Vec<_> = v[1].messages.iter().filter(|m| m.kind == VIDEO).collect();
    assert_eq!(video[0].data[1], 0, "headers again");
    assert_eq!((video[1].data[0], video[1].time), (0x17, 0), "begins anew with a keyframe");
    assert!(video.len() > 20);
}

#[test]
fn nobody_listening_is_noticed() {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let s = Streamer::start(Config { retries: 0, ..config(&format!("rtmp://127.0.0.1:{port}/live")) });
    wait(&s, |s| *s == Status::Ended(Some("The server does not answer".into())));
}

#[test]
fn a_slow_connection_drops_frames_and_lowers_the_bitrate() {
    // Sends 8.6 Mbit/s into 2.4 for three seconds.
    let slow = Some((300_000, Duration::from_secs(3)));
    let server = Server::start(Rules { slow, ..Default::default() });
    let s = Streamer::start(config(&server.url));
    wait(&s, |s| *s == Status::Live);
    let frames = feed(&s, 4.0, 18_000);
    s.stop(false);
    wait(&s, |s| *s == Status::Ended(None));
    let (dropped, sent) = (s.progress.dropped.load(Relaxed), s.progress.sent.load(Relaxed));
    assert_eq!(dropped + sent, frames);
    assert!(dropped > 20 && sent > 40, "{dropped} dropped, {sent} sent");
    let kbps = s.progress.kbps.load(Relaxed);
    assert!((400..4000).contains(&kbps), "{kbps}");
    // After a gap, the picture always goes on with a frame that needs no other.
    let v = server.visits.lock();
    let video: Vec<_> = v[0].messages.iter().filter(|m| m.kind == VIDEO && m.data[1] == 1).collect();
    let mut broken = false;
    for w in video.windows(2) {
        let (number, kind) = (|m: &&rtmp::Message| *m.data.last().unwrap(), w[1].data[9] & 0x60);
        let gap = (number(&w[1]) | 1) as i32 - (number(&w[0]) | 1) as i32;
        // Small gaps are the frames nothing depends on.
        broken |= gap.rem_euclid(256) > 6;
        broken &= w[1].data[0] != 0x17;
        assert!(!broken, "a picture whose reference is missing, kind {kind:#x}");
    }
}

#[test]
fn a_delayed_stream_waits() {
    let server = Server::start(Rules::default());
    let s = Streamer::start(Config { delay: SECOND, ..config(&server.url) });
    wait(&s, |s| *s == Status::Live);
    feed(&s, 0.5, 100);
    assert_eq!(s.progress.sent.load(Relaxed), 0);
    s.stop(false);
    std::thread::sleep(Duration::from_millis(200));
    assert!(!s.ended(), "the held back part still goes out");
    wait(&s, |s| *s == Status::Ended(None));
    assert_eq!(s.progress.sent.load(Relaxed), 30);
}
