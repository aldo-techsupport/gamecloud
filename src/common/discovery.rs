use std::net::UdpSocket;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const DISCOVERY_PORT: u16 = 27016;
const BROADCAST_INTERVAL: Duration = Duration::from_secs(1);
const MAGIC: &[u8] = b"GE_DISCOVER";
const RESPONSE: &[u8] = b"GE_HOST_HERE";

#[derive(Clone, Debug)]
pub struct DiscoveredHost {
    pub ip: String,
    pub port: u16,
    pub hostname: String,
    pub screen_w: u32,
    pub screen_h: u32,
    pub last_seen: Instant,
}

pub struct DiscoveryServer {
    running: Arc<Mutex<bool>>,
}

impl DiscoveryServer {
    pub fn start(host_port: u16, hostname: &str, screen_w: u32, screen_h: u32) -> Self {
        let running = Arc::new(Mutex::new(true));
        let running_clone = running.clone();
        let hostname = hostname.to_string();

        thread::spawn(move || {
            let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
                Ok(s) => s,
                Err(_) => {
                    match UdpSocket::bind(("0.0.0.0", 0)) {
                        Ok(s) => {
                            eprintln!("[DISCOVERY] Port {} busy, using random port", DISCOVERY_PORT);
                            s
                        }
                        Err(e) => {
                            eprintln!("[DISCOVERY] Failed to bind: {}", e);
                            return;
                        }
                    }
                }
            };
            socket.set_broadcast(true).ok();
            socket.set_read_timeout(Some(Duration::from_millis(500))).ok();

            let mut buf = [0u8; 1024];
            let mut last_broadcast = Instant::now() - BROADCAST_INTERVAL;

            while *running_clone.lock().unwrap() {
                // Listen for discovery requests
                match socket.recv_from(&mut buf) {
                    Ok((len, from)) => {
                        if len >= MAGIC.len() && &buf[..MAGIC.len()] == MAGIC {
                            // Parse port from request: "GE_DISCOVER"
                            let response = format!("{}:{}:{}:{}:{}",
                                RESPONSE_STR, host_port, hostname, screen_w, screen_h);
                            socket.send_to(response.as_bytes(), from).ok();
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => {}
                }

                // Periodic broadcast announce
                if last_broadcast.elapsed() >= BROADCAST_INTERVAL {
                    let announce = format!("GE_ANNOUNCE:{}:{}:{}:{}",
                        host_port, hostname, screen_w, screen_h);
                    socket.send_to(announce.as_bytes(), ("255.255.255.255", DISCOVERY_PORT)).ok();
                    last_broadcast = Instant::now();
                }
            }
        });

        Self { running }
    }

    pub fn stop(&self) {
        *self.running.lock().unwrap() = false;
    }
}

impl Drop for DiscoveryServer {
    fn drop(&mut self) { self.stop(); }
}

const RESPONSE_STR: &str = "GE_HOST_HERE";

pub struct DiscoveryClient {
    hosts: Arc<Mutex<Vec<DiscoveredHost>>>,
    running: Arc<Mutex<bool>>,
}

impl DiscoveryClient {
    pub fn start() -> Self {
        let hosts: Arc<Mutex<Vec<DiscoveredHost>>> = Arc::new(Mutex::new(Vec::new()));
        let running = Arc::new(Mutex::new(true));
        let hosts_clone = hosts.clone();
        let running_clone = running.clone();

        thread::spawn(move || {
            let socket = match UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)) {
                Ok(s) => s,
                Err(_) => {
                    // Port might be in use by discovery server, try any port
                    UdpSocket::bind("0.0.0.0:0").unwrap()
                }
            };
            socket.set_broadcast(true).ok();
            socket.set_read_timeout(Some(Duration::from_millis(500))).ok();

            // Send initial discovery broadcast
            socket.send_to(MAGIC, ("255.255.255.255", DISCOVERY_PORT)).ok();

            let mut buf = [0u8; 1024];
            let mut last_scan = Instant::now() - Duration::from_secs(5);

            while *running_clone.lock().unwrap() {
                // Periodic scan
                if last_scan.elapsed() >= Duration::from_secs(3) {
                    socket.send_to(MAGIC, ("255.255.255.255", DISCOVERY_PORT)).ok();
                    last_scan = Instant::now();

                    // Remove stale hosts (not seen for 10 seconds)
                    hosts_clone.lock().unwrap().retain(|h| h.last_seen.elapsed() < Duration::from_secs(10));
                }

                match socket.recv_from(&mut buf) {
                    Ok((len, from)) => {
                        let msg = String::from_utf8_lossy(&buf[..len]);

                        if msg.starts_with("GE_HOST_HERE:") {
                            // Response to our discovery
                            let parts: Vec<&str> = msg.split(':').collect();
                            if parts.len() >= 5 {
                                let host = DiscoveredHost {
                                    ip: from.ip().to_string(),
                                    port: parts[1].parse().unwrap_or(27015),
                                    hostname: parts[2].to_string(),
                                    screen_w: parts[3].parse().unwrap_or(1920),
                                    screen_h: parts[4].parse().unwrap_or(1080),
                                    last_seen: Instant::now(),
                                };
                                Self::upsert_host(&hosts_clone, host);
                            }
                        } else if msg.starts_with("GE_ANNOUNCE:") {
                            // Periodic announce from host
                            let parts: Vec<&str> = msg.split(':').collect();
                            if parts.len() >= 5 {
                                let host = DiscoveredHost {
                                    ip: from.ip().to_string(),
                                    port: parts[1].parse().unwrap_or(27015),
                                    hostname: parts[2].to_string(),
                                    screen_w: parts[3].parse().unwrap_or(1920),
                                    screen_h: parts[4].parse().unwrap_or(1080),
                                    last_seen: Instant::now(),
                                };
                                Self::upsert_host(&hosts_clone, host);
                            }
                        }
                    }
                    Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => {}
                }
            }
        });

        Self { hosts, running }
    }

    fn upsert_host(hosts: &Arc<Mutex<Vec<DiscoveredHost>>>, host: DiscoveredHost) {
        let mut hosts = hosts.lock().unwrap();
        if let Some(existing) = hosts.iter_mut().find(|h| h.ip == host.ip) {
            existing.port = host.port;
            existing.hostname = host.hostname;
            existing.screen_w = host.screen_w;
            existing.screen_h = host.screen_h;
            existing.last_seen = host.last_seen;
        } else {
            println!("[DISCOVERY] Found host: {} ({}) {}x{}", host.hostname, host.ip, host.screen_w, host.screen_h);
            hosts.push(host);
        }
    }

    pub fn get_hosts(&self) -> Vec<DiscoveredHost> {
        self.hosts.lock().unwrap().clone()
    }

    pub fn stop(&self) {
        *self.running.lock().unwrap() = false;
    }
}

impl Drop for DiscoveryClient {
    fn drop(&mut self) { self.stop(); }
}
