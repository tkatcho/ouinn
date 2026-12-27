//! How much may be on its way to a friend at once.
//!
//! What QUIC does by itself is send more and more until the router at home has no room left and starts to throw packets
//! away. By then everything else on that line waits behind a full queue, and in a game that is a high ping. Here the time
//! that packets take says how long the queue is, and the amount on its way is kept at what the line holds plus a little.
use iroh::endpoint::{Controller, ControllerFactory, ControllerMetrics, RttEstimator};
use std::any::Any;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How long the queue may be, in seconds.
const EXTRA: f64 = 0.010;
/// What a line is always taken to carry, in bytes a second. Without it, a line that someone else keeps full would leave
/// nothing for a call.
const LEAST: f64 = 150_000.0;
/// How long the shortest trip is remembered for, once or twice this.
const MEMORY: f64 = 12.0;

#[derive(Debug)]
pub struct Gentle;
impl ControllerFactory for Gentle { fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> { Box::new(Pace::new(now, mtu)) } }

#[derive(Clone, Debug)]
pub struct Pace {
    zero: Instant, mtu: f64, /// Bytes that may be on their way.
    room: f64, /// The shortest trip lately, and in the stretch before that. Seconds, as everything here.
    base: [f64; 2], turned: f64, /// When the queue was last seen empty, or emptied on purpose.
    clear: f64, /// Still finding out how much the line holds.
    quick: bool, /// This round: since when, the shortest trip, how many packets, how many of them came while more was waiting.
    since: f64, low: f64, count: u32, busy: u32, /// How far the emptying goes, and what comes back after it.
    drain: Option<f64>, /// Bytes that arrived and were lost lately.
    came: f64, lost: f64, cut: f64,
}
impl Pace {
    fn new(now: Instant, mtu: u16) -> Self { let m = mtu as f64; Self { zero: now, mtu: m, room: m * 12.0, base: [f64::MAX; 2], turned: 0.0, clear: 0.0, quick: true, since: 0.0, low: f64::MAX, count: 0, busy: 0, drain: None, came: 0.0, lost: 0.0, cut: -9.0 } }
    fn at(&self, t: Instant) -> f64 { t.saturating_duration_since(self.zero).as_secs_f64() }
    fn base(&self) -> f64 { self.base[0].min(self.base[1]) }
    /// Counted with the empty line. With the trip as it is now, a longer queue would allow an even longer one.
    fn least(&self) -> f64 { (LEAST * self.base().min(1.0)).max(self.mtu * 4.0) }
    /// A packet arrived after `trip`. `idle` when there was nothing more to send at the time.
    fn came(&mut self, t: f64, trip: f64, bytes: f64, idle: bool) {
        if t - self.turned > MEMORY { self.base = [trip, self.base[0]]; self.turned = t }
        self.base[0] = self.base[0].min(trip);
        self.low = self.low.min(trip);
        self.count += 1;
        self.busy += !idle as u32;
        self.came += bytes;
        // About one trip, and enough packets that the shortest means something.
        if t - self.since < self.base().max(0.01) || self.count < 6 { return }
        self.round(t);
        (self.since, self.low, self.count, self.busy) = (t, f64::MAX, 0, 0);
    }
    fn round(&mut self, t: f64) {
        let (base, queue) = (self.base(), self.low - self.base());
        if queue < 0.002 { self.clear = t }
        if self.came > 400_000.0 { self.came /= 2.0; self.lost /= 2.0 }
        // The emptying is over, and the shortest trip is known again.
        if let Some(back) = self.drain.take() { self.room = back; self.clear = t; return }
        if queue > EXTRA {
            self.quick = false;
            // In step with how much too long it takes.
            self.room *= ((base + EXTRA * 0.7) / self.low).max(0.5);
        } else if self.busy * 2 > self.count {
            if self.quick && queue < EXTRA / 3.0 { self.room *= 1.8 } else { self.quick = false; self.room += (self.room * 0.25 * (1.0 - queue / EXTRA)).max(self.mtu) }
        }
        // A queue that never quite empties would slowly be taken for the length of the line.
        if t - self.clear > MEMORY * 0.7 && !self.quick { self.drain = Some(self.room); self.room *= 0.5 }
        self.room = self.room.clamp(self.least(), 64e6);
    }
    fn lost(&mut self, t: f64, bytes: f64, all: bool) {
        self.lost += bytes;
        if all { self.room = self.least(); return }
        // A packet now and then goes missing on any wireless line. That is no reason to slow down.
        if self.lost > (self.came + self.lost) * 0.04 && self.lost > self.mtu * 3.0 && t - self.cut > self.base().clamp(0.03, 0.5) * 1.5 {
            (self.quick, self.cut, self.drain) = (false, t, None);
            self.room = (self.room * 0.7).max(self.least());
        }
    }
}
impl Controller for Pace {
    fn on_ack(&mut self, now: Instant, sent: Instant, bytes: u64, _: u64, idle: bool, _: &RttEstimator) { let t = self.at(now); self.came(t, now.saturating_duration_since(sent).as_secs_f64(), bytes as f64, idle) }
    fn on_congestion_event(&mut self, now: Instant, _: Instant, all: bool, ecn: bool, bytes: u64, _: u64) {
        let t = self.at(now);
        if ecn { if t - self.cut > self.base().clamp(0.03, 0.5) { self.cut = t; self.quick = false; self.room = (self.room * 0.8).max(self.least()) } } else { self.lost(t, bytes as f64, all) }
    }
    fn on_mtu_update(&mut self, mtu: u16) { self.mtu = mtu as f64; self.room = self.room.max(self.mtu * 4.0) }
    fn window(&self) -> u64 { self.room as u64 }
    fn metrics(&self) -> ControllerMetrics { let mut m = ControllerMetrics::default(); m.congestion_window = self.window(); m }
    fn clone_box(&self) -> Box<dyn Controller> { Box::new(self.clone()) }
    fn initial_window(&self) -> u64 { (self.mtu * 12.0) as u64 }
    fn into_any(self: Box<Self>) -> Box<dyn Any> { self }
}

/// The settings of every connection.
pub fn transport() -> iroh::endpoint::QuicTransportConfig {
    let b = iroh::endpoint::QuicTransportConfig::builder().keep_alive_interval(Duration::from_secs(4)).max_idle_timeout(Duration::from_secs(16).try_into().ok()).datagram_receive_buffer_size(Some(256 << 10));
    b.congestion_controller_factory(Arc::new(Gentle)).build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::net::{SocketAddr, UdpSocket};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

    /// A line at home: so many bits a second up, a router that holds `holds` seconds of them, and so far away.
    struct Line { addr: SocketAddr, wait: Arc<AtomicU64>, off: Arc<AtomicBool>, seen: Arc<AtomicU64> }
    fn line(to: SocketAddr, bits: f64, holds: f64, far: f64, loses: u32) -> Line {
        let (s, back) = (UdpSocket::bind("127.0.0.1:0").unwrap(), UdpSocket::bind("127.0.0.1:0").unwrap());
        // Windows rounds a short timeout for reading up to a long one, so nothing waits in there.
        s.set_nonblocking(true).unwrap();
        back.set_nonblocking(true).unwrap();
        let l = Line { addr: s.local_addr().unwrap(), wait: Arc::default(), off: Arc::default(), seen: Arc::default() };
        let (wait, off, seen) = (l.wait.clone(), l.off.clone(), l.seen.clone());
        std::thread::spawn(move || {
            let (mut from, mut free, mut n) = (None, Instant::now(), 0u32);
            let mut q: VecDeque<(Instant, SocketAddr, Vec<u8>)> = VecDeque::new();
            let mut b = vec![0u8; 65536];
            while !off.load(Relaxed) {
                let mut idle = true;
                while let Ok((k, _)) = back.recv_from(&mut b) { idle = false; if let Some(f) = from { q.push_back((Instant::now() + Duration::from_secs_f64(far / 2.0), f, b[..k].to_vec())) } }
                if let Ok((k, who)) = s.recv_from(&mut b) {
                    idle = false;
                    let now = Instant::now();
                    from = Some(who);
                    free = free.max(now);
                    n += 1;
                    if (free - now).as_secs_f64() < holds && (loses == 0 || n % loses != 0) { free += Duration::from_secs_f64((k + 28) as f64 * 8.0 / bits); seen.fetch_add(k as u64, Relaxed); q.push_back((free + Duration::from_secs_f64(far / 2.0), to, b[..k].to_vec())) }
                }
                let now = Instant::now();
                wait.store((free.saturating_duration_since(now).as_secs_f64() * 1e6) as u64, Relaxed);
                let mut k = 0;
                while k < q.len() { if q[k].0 <= now { let x = q.remove(k).unwrap(); let _ = if x.1 == to { &back } else { &s }.send_to(&x.2, x.1); } else { k += 1 } }
                if idle { std::thread::sleep(Duration::from_micros(300)) }
            }
        });
        l
    }
    /// Send as much as goes for a while. Gives how much of the line was used, and how long everyone else had to wait in
    /// milliseconds: usually, and at worst (one time in twenty).
    async fn fill(gentle: bool, bits: f64, far: f64, loses: u32) -> (f64, f64, f64) {
        // Without iroh around it, which would find a way past the router. What decides how much is sent is the same.
        let mut t = noq::TransportConfig::default();
        if gentle { t.congestion_controller_factory(Arc::new(Gentle)); }
        let t = Arc::new(t);
        let id = rcgen::generate_simple_self_signed(vec!["friend".into()]).unwrap();
        let key = rustls::pki_types::PrivatePkcs8KeyDer::from(id.signing_key.serialize_der());
        let mut trust = rustls::RootCertStore::empty();
        trust.add(id.cert.der().clone()).unwrap();
        let mut sc = noq::ServerConfig::with_single_cert(vec![id.cert.der().clone()], key.into()).unwrap();
        sc.transport_config(t.clone());
        let mut cc = noq::ClientConfig::with_root_certificates(Arc::new(trust)).unwrap();
        cc.transport_config(t);
        let here: SocketAddr = "127.0.0.1:0".parse().unwrap();
        let (a, b) = (noq::Endpoint::client(here).unwrap(), noq::Endpoint::server(sc, here).unwrap());
        let l = line(b.local_addr().unwrap(), bits, 0.25, far, loses);
        tokio::spawn(async move { let c = b.accept().await.unwrap().await.unwrap(); let mut r = c.accept_uni().await.unwrap(); let mut x = vec![0; 65536]; while let Ok(Some(_)) = r.read(&mut x).await {} });
        let c = a.connect_with(cc, l.addr, "friend").unwrap().await.unwrap();
        let mut s = c.open_uni().await.unwrap();
        let send = tokio::spawn(async move { let x = vec![7u8; 16384]; while s.write_all(&x).await.is_ok() {} });
        tokio::time::sleep(Duration::from_secs(2)).await;
        let (at, t, mut w) = (l.seen.load(Relaxed), Instant::now(), vec![]);
        while t.elapsed().as_secs() < 5 { tokio::time::sleep(Duration::from_millis(3)).await; w.push(l.wait.load(Relaxed) as f64 / 1000.0) }
        let used = (l.seen.load(Relaxed) - at) as f64 * 8.0 / t.elapsed().as_secs_f64() / bits;
        send.abort();
        l.off.store(true, Relaxed);
        w.sort_by(f64::total_cmp);
        (used, w[w.len() / 2], w[w.len() * 95 / 100])
    }
    fn compare(cases: &[(f64, f64, u32)]) {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        for (mbit, far, loses) in cases.iter().copied() {
            let run = |gentle| rt.block_on(fill(gentle, mbit * 1e6, far, loses));
            let (old, new) = (run(false), run(true));
            println!("proof: sending all it can on {mbit} Mbit{}: the ping of a game goes up by {:.0} ms, at worst {:.0} (before: {:.0} and {:.0}), using {:.0}% of the line (before: {:.0}%)", if loses > 0 { " that loses packets" } else { "" }, new.1, new.2, old.1, old.2, new.0 * 100.0, old.0 * 100.0);
            // Generous, because it runs in real time on whatever computer does the testing.
            assert!(new.1 < 60.0 && new.0 > 0.25, "{new:?}");
        }
    }
    #[test]
    fn a_full_upload_leaves_the_ping_alone() { compare(&[(10.0, 0.02, 0)]) }
    #[test]
    #[ignore]
    fn on_all_sorts_of_lines() { compare(&[(5.0, 0.04, 0), (20.0, 0.1, 0), (10.0, 0.03, 100), (3.0, 0.03, 0)]) }
}
