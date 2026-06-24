use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use winapi::shared::minwindef::*;
use winapi::um::winuser::*;
use winapi::um::xinput::{XInputGetState, XINPUT_STATE};

use gaming_enjoy::common::audio::{AudioManager, AudioCapture};
use gaming_enjoy::common::capture::{MultiMonitorCapture, MonitorInfo};
use gaming_enjoy::common::clipboard::ClipboardSync;
use gaming_enjoy::common::congestion::CongestionController;
use gaming_enjoy::common::discovery::{DiscoveredHost, DiscoveryClient, DiscoveryServer};
use gaming_enjoy::common::encoder::{H264Decoder, H264Encoder};
use gaming_enjoy::common::network::Network;
use gaming_enjoy::common::protocol::*;

enum Mode { Select, Host, Client }

struct ScreenCapture {
    capture: MultiMonitorCapture,
}

impl ScreenCapture {
    fn new() -> Result<Self, String> {
        let capture = MultiMonitorCapture::new()
            .map_err(|e| format!("DXGI init failed: {}", e))?;
        Ok(Self { capture })
    }

    fn monitors(&self) -> Vec<MonitorInfo> {
        self.capture.monitors()
    }

    fn select_monitor(&mut self, index: usize) -> bool {
        self.capture.select_monitor(index)
    }

    fn capture(&mut self) -> Option<(Vec<u8>, u32, u32)> {
        let w = self.capture.width();
        let h = self.capture.height();
        self.capture.capture().map(|data| {
            (data.to_vec(), w, h)
        })
    }

    fn width(&self) -> u32 { self.capture.width() }
    fn height(&self) -> u32 { self.capture.height() }
}

struct InputHandler {
    screen_w: u32,
    screen_h: u32,
    perm_mouse: bool,
    perm_keyboard: bool,
    perm_gamepad: bool,
}

impl InputHandler {
    fn new(screen_w: u32, screen_h: u32) -> Self {
        Self { screen_w, screen_h, perm_mouse: true, perm_keyboard: true, perm_gamepad: true }
    }

    fn handle_mouse(&self, msg: &InputMouseMsg) {
        if !self.perm_mouse { return; }
        unsafe {
            let mut input: INPUT = std::mem::zeroed();
            input.type_ = INPUT_MOUSE;
            if msg.abs_x >= 0 && msg.abs_y >= 0 && self.screen_w > 0 && self.screen_h > 0 {
                input.u.mi_mut().dx = ((msg.abs_x as f64 * 65535.0) / self.screen_w as f64) as i32;
                input.u.mi_mut().dy = ((msg.abs_y as f64 * 65535.0) / self.screen_h as f64) as i32;
                input.u.mi_mut().dwFlags = MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE;
            } else {
                input.u.mi_mut().dx = msg.dx;
                input.u.mi_mut().dy = msg.dy;
                input.u.mi_mut().dwFlags = MOUSEEVENTF_MOVE;
            }
            SendInput(1, &mut input, std::mem::size_of::<INPUT>() as i32);
            if msg.buttons & 1 != 0 {
                let mut c: INPUT = std::mem::zeroed(); c.type_ = INPUT_MOUSE;
                c.u.mi_mut().dwFlags = MOUSEEVENTF_LEFTDOWN;
                SendInput(1, &mut c, std::mem::size_of::<INPUT>() as i32);
            }
            if msg.buttons & 2 != 0 {
                let mut c: INPUT = std::mem::zeroed(); c.type_ = INPUT_MOUSE;
                c.u.mi_mut().dwFlags = MOUSEEVENTF_RIGHTDOWN;
                SendInput(1, &mut c, std::mem::size_of::<INPUT>() as i32);
            }
            if msg.wheel != 0 {
                let mut s: INPUT = std::mem::zeroed(); s.type_ = INPUT_MOUSE;
                s.u.mi_mut().mouseData = msg.wheel as DWORD;
                s.u.mi_mut().dwFlags = MOUSEEVENTF_WHEEL;
                SendInput(1, &mut s, std::mem::size_of::<INPUT>() as i32);
            }
        }
    }

    fn handle_key(&self, msg: &InputKeyMsg) {
        if !self.perm_keyboard { return; }
        unsafe {
            let mut input: INPUT = std::mem::zeroed();
            input.type_ = INPUT_KEYBOARD;
            input.u.ki_mut().wVk = msg.vk_code;
            if !msg.key_down { input.u.ki_mut().dwFlags = KEYEVENTF_KEYUP; }
            if msg.is_extended { input.u.ki_mut().dwFlags |= KEYEVENTF_EXTENDEDKEY; }
            SendInput(1, &mut input, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

struct HostState {
    stop: Arc<AtomicBool>,
    fps_rx: mpsc::Receiver<f64>,
    perms_mouse: Arc<AtomicBool>,
    perms_keyboard: Arc<AtomicBool>,
    perms_gamepad: Arc<AtomicBool>,
    connected: Arc<AtomicBool>,
    client_name: Arc<Mutex<String>>,
    fps: f64,
    monitors: Vec<MonitorInfo>,
    selected_monitor: Arc<Mutex<usize>>,
}

struct PendingFrame {
    data: Vec<u8>,
    w: u32,
    h: u32,
    total_frags: u16,
    recv: Vec<bool>,
    cnt: u16,
    codec: u8,
    is_keyframe: bool,
}

struct ClientState {
    net: Network,
    texture: Option<egui::TextureHandle>,
    audio: Option<AudioManager>,
    decoder: Option<H264Decoder>,
    connected: bool,
    host_ip: String,
    host_w: u32,
    host_h: u32,
    pending: HashMap<u32, PendingFrame>,
    fps: f64,
    recv_buf: Vec<u8>,
    frame_count: u64,
    fps_timer: Instant,
    last_ka: Instant,
    last_input: Instant,
    last_clipboard: Instant,
    clipboard: ClipboardSync,
    use_h264: bool,
    needs_keyframe: bool,
    last_handshake: Instant,
    connect_start: Instant,
    handshake_msg: Vec<u8>,
    crypto_msg: Vec<u8>,
}

struct App {
    mode: Mode,
    host: Option<HostState>,
    client: Option<ClientState>,
    host_ip_input: String,
    port: u16,
    status: String,
    perm_mouse: bool,
    perm_keyboard: bool,
    perm_gamepad: bool,
    enable_clipboard: bool,
    enable_file_transfer: bool,
    discovered: Vec<DiscoveredHost>,
    discovery: Option<DiscoveryClient>,
    disc_start: Option<Instant>,
    selected_monitor: usize,
    monitors: Vec<MonitorInfo>,
}

impl App {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let monitors = MultiMonitorCapture::new()
            .map(|c| c.monitors())
            .unwrap_or_default();

        Self {
            mode: Mode::Select,
            host: None,
            client: None,
            host_ip_input: String::new(),
            port: DEFAULT_PORT,
            status: String::new(),
            perm_mouse: true,
            perm_keyboard: true,
            perm_gamepad: true,
            enable_clipboard: true,
            enable_file_transfer: true,
            discovered: Vec::new(),
            discovery: None,
            disc_start: None,
            selected_monitor: 0,
            monitors,
        }
    }

    fn start_host(&mut self) {
        let stop = Arc::new(AtomicBool::new(false));
        let (fps_tx, fps_rx) = mpsc::channel();
        let pm = Arc::new(AtomicBool::new(self.perm_mouse));
        let pk = Arc::new(AtomicBool::new(self.perm_keyboard));
        let pg = Arc::new(AtomicBool::new(self.perm_gamepad));
        let con = Arc::new(AtomicBool::new(false));
        let cn = Arc::new(Mutex::new(String::new()));
        let port = self.port;
        let monitor = Arc::new(Mutex::new(self.selected_monitor));
        let monitors = self.monitors.clone();
        let s = stop.clone();
        let pm2 = pm.clone();
        let pk2 = pk.clone();
        let pg2 = pg.clone();
        let con2 = con.clone();
        let cn2 = cn.clone();
        let monitor2 = monitor.clone();
        std::thread::spawn(move || {
            capture_thread(port, s, fps_tx, pm2, pk2, pg2, con2, cn2, monitor2);
        });
        self.host = Some(HostState {
            stop, fps_rx, perms_mouse: pm, perms_keyboard: pk, perms_gamepad: pg,
            connected: con, client_name: cn, fps: 0.0, monitors, selected_monitor: monitor,
        });
        self.status = format!("Listening on port {}", self.port);
        self.mode = Mode::Host;
    }

    fn start_client(&mut self, ip: String) {
        if ip.is_empty() { self.status = "No host IP".into(); return; }
        let net = match Network::bind(0) {
            Ok(n) => n,
            Err(e) => { self.status = format!("{}", e); return; }
        };
        if let Err(e) = net.set_target_str(&ip, self.port) {
            self.status = format!("{}", e); return;
        }

        let pub_key = net.crypto().generate_keypair();
        let key_msg = CryptoKeyExchangeMsg { public_key: pub_key };

        let hs = HandshakeMsg::new(0, 0);
        let hs_bytes = struct_to_bytes(&hs).to_vec();
        let key_bytes = struct_to_bytes(&key_msg).to_vec();
        let _ = net.send_msg(MsgType::Handshake, &hs_bytes);
        let _ = net.send_msg(MsgType::CryptoKeyExchange, &key_bytes);

        let clipboard = ClipboardSync::new();
        clipboard.set_enabled(self.enable_clipboard);

        self.client = Some(ClientState {
            net, texture: None, audio: None, decoder: None,
            connected: false, host_ip: ip, host_w: 0, host_h: 0,
            pending: HashMap::new(), fps: 0.0, recv_buf: vec![0u8; 1_048_576],
            frame_count: 0, fps_timer: Instant::now(), last_ka: Instant::now(),
            last_input: Instant::now(), last_clipboard: Instant::now(),
            clipboard, use_h264: true, needs_keyframe: true,
            last_handshake: Instant::now(),
            connect_start: Instant::now(),
            handshake_msg: hs_bytes,
            crypto_msg: key_bytes,
        });
        self.status = "Connecting...".into();
        self.mode = Mode::Client;
    }

    fn stop_host(&mut self) {
        if let Some(ref h) = self.host {
            h.stop.store(true, Ordering::Relaxed);
        }
        self.host = None;
        self.mode = Mode::Select;
        self.status.clear();
    }

    fn stop_client(&mut self) {
        if let Some(ref c) = self.client {
            if c.connected {
                let d = DisconnectMsg { reason: 0 };
                let _ = c.net.send_msg(MsgType::Disconnect, struct_to_bytes(&d));
            }
        }
        if let Some(ref d) = self.discovery { d.stop(); }
        self.client = None;
        self.discovery = None;
        self.discovered.clear();
        self.disc_start = None;
        self.mode = Mode::Select;
        self.status.clear();
    }

    fn process_client(&mut self, ctx: &egui::Context) {
        let cl = match self.client { Some(ref mut c) => c, None => return };

        if !cl.connected {
            if cl.connect_start.elapsed().as_secs() > 15 {
                self.status = "Connection timeout".into();
                self.client = None;
                self.mode = Mode::Select;
                return;
            }
            if cl.last_handshake.elapsed().as_secs() >= 2 {
                let _ = cl.net.send_msg(MsgType::Handshake, &cl.handshake_msg);
                let _ = cl.net.send_msg(MsgType::CryptoKeyExchange, &cl.crypto_msg);
                cl.last_handshake = Instant::now();
            }
        }

        loop {
            match cl.net.try_receive(&mut cl.recv_buf) {
                Ok(Some((hdr, off, _))) => {
                    let pl_end = off + hdr.payload_size as usize;
                    let pl = if pl_end <= cl.recv_buf.len() { &cl.recv_buf[off..pl_end] } else { &cl.recv_buf[off..] };
                    match MsgType::from_u8(hdr.msg_type) {
                        Some(MsgType::HandshakeAck) => {
                            if let Some(ack) = bytes_to_struct::<HandshakeAckMsg>(pl) {
                                if ack.accepted {
                                    let sid = ack.session_id;
                                    cl.connected = true;
                                    self.status = format!("Connected - Session {}", sid);
                                } else {
                                    self.status = "Rejected".into();
                                }
                            }
                        }
                        Some(MsgType::CryptoKeyExchange) => {
                            if let Some(km) = bytes_to_struct::<CryptoKeyExchangeMsg>(pl) {
                                cl.net.crypto().compute_shared_secret(&km.public_key);
                                cl.net.set_encrypted(true);
                            }
                        }
                        Some(MsgType::FrameStart) => {
                            if let Some(fs) = bytes_to_struct::<FrameStartMsg>(pl) {
                                let total_size = fs.total_size as usize;
                                let total_frags = fs.total_fragments as usize;
                                if total_size == 0 || total_size > MAX_FRAME_SIZE || total_frags == 0 || total_frags > MAX_FRAGMENTS {
                                    continue;
                                }
                                cl.host_w = fs.width;
                                cl.host_h = fs.height;
                                cl.use_h264 = fs.codec == VideoCodec::H264 as u8;

                                if cl.needs_keyframe && fs.is_keyframe == 0 {
                                    let _ = cl.net.send_msg(MsgType::FrameKeyRequest, &[]);
                                    continue;
                                }
                                cl.needs_keyframe = false;

                                cl.pending.insert(fs.frame_id, PendingFrame {
                                    data: vec![0u8; total_size.min(MAX_FRAME_SIZE)],
                                    w: fs.width, h: fs.height,
                                    total_frags: total_frags.min(MAX_FRAGMENTS) as u16,
                                    recv: vec![false; total_frags.min(MAX_FRAGMENTS)],
                                    cnt: 0,
                                    codec: fs.codec,
                                    is_keyframe: fs.is_keyframe != 0,
                                });
                            }
                        }
                        Some(MsgType::FrameData) => {
                            if let Some(fdm) = bytes_to_struct::<FrameDataMsg>(pl) {
                                let fid = fdm.frame_id;
                                let fi = fdm.fragment_idx;
                                let ds = fdm.data_size;
                                if let Some(pf) = cl.pending.get_mut(&fid) {
                                    let ds2 = off + std::mem::size_of::<FrameDataMsg>();
                                    let de = ds2 + ds as usize;
                                    let max_end = off + hdr.payload_size as usize;
                                    if de <= max_end && de <= cl.recv_buf.len() {
                                        let fo = fi as usize * MAX_FRAGMENT_SIZE;
                                        if fo + ds as usize <= pf.data.len() {
                                            pf.data[fo..fo + ds as usize].copy_from_slice(&cl.recv_buf[ds2..de]);
                                        }
                                        if !pf.recv[fi as usize] {
                                            pf.recv[fi as usize] = true;
                                            pf.cnt += 1;
                                        }
                                        if pf.cnt >= pf.total_frags {
                                            if pf.codec == VideoCodec::H264 as u8 {
                                                if cl.decoder.is_none() {
                                                    cl.decoder = H264Decoder::new().ok();
                                                }
                                                if let Some(ref mut dec) = cl.decoder {
                                                    if let Some(decoded) = dec.decode(&pf.data) {
                                                        update_tex(ctx, &mut cl.texture, &decoded.data, decoded.width, decoded.height);
                                                        cl.frame_count += 1;
                                                    }
                                                }
                                            } else {
                                                update_tex(ctx, &mut cl.texture, &pf.data, pf.w, pf.h);
                                                cl.frame_count += 1;
                                            }
                                            let a = FrameAckMsg { frame_id: fid, rtt_us: 0 };
                                            let _ = cl.net.send_msg(MsgType::FrameAck, struct_to_bytes(&a));
                                            cl.pending.remove(&fid);
                                        }
                                    }
                                }
                            }
                        }
                        Some(MsgType::AudioData) => {
                            if cl.audio.is_none() {
                                cl.audio = AudioManager::new_playback(48000, 2).ok();
                            }
                            if let Some(ref am) = cl.audio {
                                let ads = std::mem::size_of::<AudioDataMsg>();
                                if pl.len() > ads {
                                    am.feed_encoded(&pl[ads..]);
                                }
                            }
                        }
                        Some(MsgType::ClipboardData) => {
                            if let Some(cm) = bytes_to_struct::<ClipboardMsg>(pl) {
                                if cm.data_size > 0 {
                                    let data_start = std::mem::size_of::<ClipboardMsg>();
                                    let data_end = data_start + cm.data_size as usize;
                                    if data_end <= pl.len() {
                                        if let Ok(text) = std::str::from_utf8(&pl[data_start..data_end]) {
                                            cl.clipboard.set_content(text);
                                        }
                                    }
                                }
                            }
                        }
                        Some(MsgType::QualityAdjust) => {
                            if let Some(adj) = bytes_to_struct::<QualityAdjustMsg>(pl) {
                                let q = adj.quality;
                                let fps = adj.fps_cap;
                                let bw = adj.bitrate_kbps;
                                self.status = format!("Quality: q={} fps={} bw={}kbps", q, fps, bw);
                            }
                        }
                        Some(MsgType::Disconnect) => {
                            cl.connected = false;
                            self.status = "Host disconnected".into();
                        }
                        Some(MsgType::KeepAlive) => {
                            let _ = cl.net.send_msg(MsgType::KeepAlive, pl);
                        }
                        _ => {}
                    }
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }

        let now = Instant::now();
        if now.duration_since(cl.fps_timer).as_secs_f64() >= 1.0 {
            cl.fps = cl.frame_count as f64 / now.duration_since(cl.fps_timer).as_secs_f64();
            cl.frame_count = 0;
            cl.fps_timer = now;
        }

        if cl.connected && cl.last_ka.elapsed().as_secs() >= 3 {
            let ka = KeepAliveMsg {
                timestamp_us: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_micros() as u64,
            };
            let _ = cl.net.send_msg(MsgType::KeepAlive, struct_to_bytes(&ka));
            cl.last_ka = now;
        }

        if cl.connected && cl.last_input.elapsed().as_millis() >= 16 {
            poll_pad(&cl.net);
            cl.last_input = now;
        }

        if cl.connected && cl.last_clipboard.elapsed().as_millis() >= 500 {
            if let Some(text) = cl.clipboard.has_changed() {
                let text_bytes = text.as_bytes();
                let cm = ClipboardMsg { data_type: 1, data_size: text_bytes.len() as u32 };
                let cm_bytes = struct_to_bytes(&cm);
                let mut payload = Vec::with_capacity(cm_bytes.len() + text_bytes.len());
                payload.extend_from_slice(cm_bytes);
                payload.extend_from_slice(text_bytes);
                let _ = cl.net.send_msg(MsgType::ClipboardData, &payload);
            }
            cl.last_clipboard = now;
        }
    }

    fn render_select(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.label(egui::RichText::new("Gaming Enjoy").size(48.0).strong()
                    .color(egui::Color32::from_rgb(100, 200, 255)));
                ui.add_space(8.0);
                ui.label(egui::RichText::new("LAN Remote Desktop & Game Streaming")
                    .size(18.0).color(egui::Color32::GRAY));
                ui.add_space(40.0);

                let btn = egui::vec2(280.0, 60.0);

                if ui.add_sized(btn, egui::Button::new(
                    egui::RichText::new("🖥 Host").size(24.0)
                )).clicked() {
                    self.start_host();
                }
                ui.add_space(12.0);

                if ui.add_sized(btn, egui::Button::new(
                    egui::RichText::new("🎮 Connect").size(24.0)
                )).clicked() {
                    self.mode = Mode::Client;
                    self.status = "Select a host or enter IP".into();
                }

                ui.add_space(40.0);

                ui.group(|ui| {
                    ui.label(egui::RichText::new("Settings").size(16.0).strong());
                    ui.separator();
                    ui.checkbox(&mut self.perm_mouse, "Mouse Input");
                    ui.checkbox(&mut self.perm_keyboard, "Keyboard Input");
                    ui.checkbox(&mut self.perm_gamepad, "Gamepad Input");
                    ui.checkbox(&mut self.enable_clipboard, "Clipboard Sync");
                    ui.checkbox(&mut self.enable_file_transfer, "File Transfer");

                    if !self.monitors.is_empty() {
                        ui.add_space(8.0);
                        ui.label("Primary Monitor:");
                        egui::ComboBox::from_id_salt("monitor_select")
                            .selected_text(format!("{} {}x{}",
                                self.monitors[self.selected_monitor].name,
                                self.monitors[self.selected_monitor].width,
                                self.monitors[self.selected_monitor].height))
                            .show_ui(ui, |ui| {
                                for (i, m) in self.monitors.iter().enumerate() {
                                    ui.selectable_value(&mut self.selected_monitor, i,
                                        format!("{} {}x{}{}", m.name, m.width, m.height,
                                            if m.is_primary { " (primary)" } else { "" }));
                                }
                            });
                    }
                });

                ui.add_space(20.0);
                ui.label(egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .size(12.0).color(egui::Color32::DARK_GRAY));
                if !self.status.is_empty() {
                    ui.add_space(10.0);
                    ui.label(egui::RichText::new(&self.status)
                        .color(egui::Color32::from_rgb(255, 100, 100)));
                }
            });
        });
    }

    fn render_host(&mut self, ctx: &egui::Context) {
        if let Some(ref h) = self.host {
            let fps = h.fps_rx.try_iter().last();
            if let Some(f) = fps {
                if let Some(ref mut host) = self.host { host.fps = f; }
            }
        }

        egui::TopBottomPanel::top("ht").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Gaming Enjoy - Host Mode")
                    .size(20.0).strong()
                    .color(egui::Color32::from_rgb(100, 200, 255)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let status_color = if self.host.as_ref().map_or(false, |h| h.connected.load(Ordering::Relaxed)) {
                        egui::Color32::from_rgb(100, 255, 100)
                    } else {
                        egui::Color32::YELLOW
                    };
                    let status_text = if self.host.as_ref().map_or(false, |h| h.connected.load(Ordering::Relaxed)) {
                        "Connected"
                    } else {
                        "Listening..."
                    };
                    ui.label(egui::RichText::new(status_text).color(status_color));
                });
            });
        });

        egui::SidePanel::left("hl").default_width(220.0).show(ctx, |ui| {
            ui.heading("Status");
            ui.separator();
            if let Some(ref h) = self.host {
                let (st, sc) = if h.connected.load(Ordering::Relaxed) {
                    (format!("Client: {}", h.client_name.lock().unwrap()),
                     egui::Color32::from_rgb(100, 255, 100))
                } else {
                    ("Waiting...".into(), egui::Color32::YELLOW)
                };
                ui.label(egui::RichText::new(&st).color(sc));
                ui.label(format!("IP: {}", Network::local_ip()));
                ui.label(format!("Port: {}", self.port));
                ui.label(egui::RichText::new(format!("FPS: {:.1}", h.fps)).size(16.0).strong());
                ui.label(format!("Codec: H.264"));
                ui.label(format!("Encryption: AES-256-GCM"));
            }

            ui.add_space(16.0);
            ui.heading("Permissions");
            ui.separator();
            ui.checkbox(&mut self.perm_mouse, "Mouse");
            ui.checkbox(&mut self.perm_keyboard, "Keyboard");
            ui.checkbox(&mut self.perm_gamepad, "Gamepad");
            ui.checkbox(&mut self.enable_clipboard, "Clipboard");
            if let Some(ref h) = self.host {
                h.perms_mouse.store(self.perm_mouse, Ordering::Relaxed);
                h.perms_keyboard.store(self.perm_keyboard, Ordering::Relaxed);
                h.perms_gamepad.store(self.perm_gamepad, Ordering::Relaxed);
            }

            ui.add_space(16.0);
            ui.heading("Monitor");
            ui.separator();
            if let Some(ref h) = self.host {
                for m in &h.monitors {
                    let is_active = *h.selected_monitor.lock().unwrap() == m.index as usize;
                    let label = format!("{} {}x{}{}", m.name, m.width, m.height,
                        if m.is_primary { " (P)" } else { "" });
                    if ui.selectable_label(is_active, &label).clicked() {
                        *h.selected_monitor.lock().unwrap() = m.index as usize;
                    }
                }
            }

            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                if ui.add_sized([180.0, 36.0], egui::Button::new(
                    egui::RichText::new("Stop").size(16.0)
                        .color(egui::Color32::from_rgb(255, 100, 100))
                )).clicked() {
                    self.stop_host();
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() / 2.0 - 50.0);
                let connected = self.host.as_ref().map_or(false, |h| h.connected.load(Ordering::Relaxed));
                if connected {
                    let cn = self.host.as_ref()
                        .map(|h| h.client_name.lock().unwrap().clone())
                        .unwrap_or_default();
                    ui.label(egui::RichText::new(format!("Streaming to {}", cn))
                        .size(24.0).color(egui::Color32::from_rgb(100, 255, 100)));
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Your screen is being shared")
                        .size(16.0).color(egui::Color32::GRAY));
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new("H.264 Hardware Encoded | AES-256 Encrypted")
                        .size(14.0).color(egui::Color32::from_rgb(100, 200, 255)));
                } else {
                    ui.label(egui::RichText::new("Waiting for client...")
                        .size(24.0).color(egui::Color32::YELLOW));
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(format!("IP: {}", Network::local_ip()))
                        .size(16.0).color(egui::Color32::GRAY));
                }
            });
        });
    }

    fn render_client(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("ct").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Gaming Enjoy - Client")
                    .size(20.0).strong()
                    .color(egui::Color32::from_rgb(100, 200, 255)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (s, c) = if let Some(ref cl) = self.client {
                        if cl.connected {
                            (format!("Connected {:.1} FPS | H.264 | Encrypted", cl.fps),
                             egui::Color32::from_rgb(100, 255, 100))
                        } else {
                            ("Connecting...".into(), egui::Color32::YELLOW)
                        }
                    } else {
                        ("Disconnected".into(), egui::Color32::GRAY)
                    };
                    ui.label(egui::RichText::new(s).color(c));
                });
            });
        });

        egui::SidePanel::left("cl").default_width(200.0).show(ctx, |ui| {
            ui.heading("LAN Discovery");
            ui.separator();
            if ui.button("Scan LAN").clicked() {
                self.discovered.clear();
                self.discovery = Some(DiscoveryClient::start());
                self.disc_start = Some(Instant::now());
                self.status = "Scanning...".into();
            }
            if let Some(ref dc) = self.discovery {
                self.discovered = dc.get_hosts();
                if let Some(s) = self.disc_start {
                    if s.elapsed().as_secs() >= 5 {
                        dc.stop();
                        self.discovery = None;
                        self.disc_start = None;
                        self.status = format!("Found {} host(s)", self.discovered.len());
                    }
                }
            }
            if !self.discovered.is_empty() {
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                    for h in &self.discovered {
                        let l = format!("{} ({}) {}x{}", h.hostname, h.ip, h.screen_w, h.screen_h);
                        if ui.selectable_label(false, &l).clicked() {
                            self.host_ip_input = h.ip.clone();
                            self.port = h.port;
                        }
                    }
                });
            }

            ui.add_space(8.0);
            ui.heading("Manual Connect");
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("IP:");
                ui.text_edit_singleline(&mut self.host_ip_input);
            });
            if ui.button("Connect").clicked() ||
                (ui.input(|i| i.key_pressed(egui::Key::Enter)) && !self.host_ip_input.is_empty())
            {
                self.start_client(self.host_ip_input.clone());
            }

            ui.add_space(12.0);
            ui.heading("Status");
            ui.separator();
            ui.label(&self.status);
            if let Some(ref cl) = self.client {
                if cl.connected {
                    ui.label(format!("Host: {}", cl.host_ip));
                    ui.label(format!("Resolution: {}x{}", cl.host_w, cl.host_h));
                    ui.label(egui::RichText::new(format!("FPS: {:.1}", cl.fps)).strong());
                    ui.label(format!("Codec: {}", if cl.use_h264 { "H.264" } else { "Raw" }));
                    ui.label(format!("Encryption: AES-256-GCM"));
                    let a = if cl.audio.is_some() { "Playing" } else { "None" };
                    ui.label(format!("Audio: {}", a));
                }
            }

            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                if ui.add_sized([180.0, 36.0], egui::Button::new(
                    egui::RichText::new("Disconnect").size(16.0)
                        .color(egui::Color32::from_rgb(255, 100, 100))
                )).clicked() {
                    self.stop_client();
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let has_tex = self.client.as_ref().map_or(false, |c| c.texture.is_some() && c.connected);
            if has_tex {
                let hw = self.client.as_ref().unwrap().host_w;
                let hh = self.client.as_ref().unwrap().host_h;
                let avail = ui.available_size();
                let aspect = hw as f32 / hh as f32;
                let (dw, dh) = if avail.x / avail.y > aspect {
                    (avail.y * aspect, avail.y)
                } else {
                    (avail.x, avail.x / aspect)
                };
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(dw, dh), egui::Sense::click_and_drag());
                let tex = self.client.as_ref().unwrap().texture.as_ref().unwrap();
                ui.put(rect, egui::Image::new(tex).fit_to_exact_size(egui::vec2(dw, dh)));

                let cl = self.client.as_ref().unwrap();
                if cl.connected && resp.hovered() {
                    if let Some(mp) = resp.hover_pos() {
                        let rx = (mp.x - rect.min.x) / dw;
                        let ry = (mp.y - rect.min.y) / dh;
                        let ax = (rx * hw as f32) as i32;
                        let ay = (ry * hh as f32) as i32;
                        let mut btns: u32 = 0;
                        if ui.input(|i| i.pointer.primary_down()) { btns |= 1; }
                        if ui.input(|i| i.pointer.secondary_down()) { btns |= 2; }
                        let scroll = ui.input(|i| i.raw_scroll_delta.y) as i16;
                        let msg = InputMouseMsg { dx: 0, dy: 0, abs_x: ax, abs_y: ay, buttons: btns, wheel: scroll };
                        let _ = cl.net.send_msg(MsgType::InputMouse, struct_to_bytes(&msg));
                    }
                }

                let cl = self.client.as_ref().unwrap();
                if cl.connected && resp.hovered() {
                    ui.input(|i| {
                        for key in [egui::Key::A,egui::Key::B,egui::Key::C,egui::Key::D,egui::Key::E,egui::Key::F,egui::Key::G,egui::Key::H,egui::Key::I,egui::Key::J,egui::Key::K,egui::Key::L,egui::Key::M,egui::Key::N,egui::Key::O,egui::Key::P,egui::Key::Q,egui::Key::R,egui::Key::S,egui::Key::T,egui::Key::U,egui::Key::V,egui::Key::W,egui::Key::X,egui::Key::Y,egui::Key::Z,egui::Key::Num0,egui::Key::Num1,egui::Key::Num2,egui::Key::Num3,egui::Key::Num4,egui::Key::Num5,egui::Key::Num6,egui::Key::Num7,egui::Key::Num8,egui::Key::Num9,egui::Key::ArrowUp,egui::Key::ArrowDown,egui::Key::ArrowLeft,egui::Key::ArrowRight,egui::Key::Space,egui::Key::Enter,egui::Key::Tab,egui::Key::Escape,egui::Key::Backspace,egui::Key::Delete,egui::Key::F1,egui::Key::F2,egui::Key::F3,egui::Key::F4,egui::Key::F5,egui::Key::F6,egui::Key::F7,egui::Key::F8,egui::Key::F9,egui::Key::F10,egui::Key::F11,egui::Key::F12] {
                            if i.key_pressed(key) {
                                if let Some(vk) = key2vk(key) {
                                    let m = InputKeyMsg { vk_code: vk, key_down: true, is_extended: ext(vk) };
                                    let _ = cl.net.send_msg(MsgType::InputKey, struct_to_bytes(&m));
                                }
                            }
                            if i.key_released(key) {
                                if let Some(vk) = key2vk(key) {
                                    let m = InputKeyMsg { vk_code: vk, key_down: false, is_extended: ext(vk) };
                                    let _ = cl.net.send_msg(MsgType::InputKey, struct_to_bytes(&m));
                                }
                            }
                        }
                    });
                }
            } else {
                ui.centered_and_justified(|ui| {
                    let msg = if self.client.as_ref().map_or(false, |c| c.connected) {
                        "Waiting for stream..."
                    } else if self.client.is_some() {
                        &self.status
                    } else {
                        "Not connected"
                    };
                    ui.label(egui::RichText::new(msg).size(20.0).color(egui::Color32::GRAY));
                });
            }
        });
    }
}

fn log(msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open("gaming_enjoy.log") {
        let _ = writeln!(f, "{}", msg);
    }
}

fn capture_thread(
    port: u16,
    stop: Arc<AtomicBool>,
    fps_tx: mpsc::Sender<f64>,
    pm: Arc<AtomicBool>,
    pk: Arc<AtomicBool>,
    pg: Arc<AtomicBool>,
    con: Arc<AtomicBool>,
    cn: Arc<Mutex<String>>,
    monitor_idx: Arc<Mutex<usize>>,
) {
    let net = match Network::bind(port) {
        Ok(n) => n,
        Err(e) => { log(&format!("[HOST] Bind failed: {}", e)); return; }
    };
    log(&format!("[HOST] Capture thread started on port {}", port));

    let mut cap = match MultiMonitorCapture::new() {
        Ok(c) => c,
        Err(e) => { log(&format!("[HOST] DXGI init failed: {}", e)); return; }
    };

    let idx = *monitor_idx.lock().unwrap();
    cap.select_monitor(idx);
    let (sw, sh) = (cap.width(), cap.height());

    let mut encoder = match H264Encoder::new(sw, sh) {
        Ok(e) => e,
        Err(e) => { log(&format!("[HOST] H264 encoder failed: {}", e)); return; }
    };

    let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Host".to_string());
    let _disc = DiscoveryServer::start(port, &hostname, sw, sh);
    let audio = AudioCapture::new().ok();
    let handler = InputHandler::new(sw, sh);
    let clipboard = ClipboardSync::new();
    let mut congestion = CongestionController::new();

    let mut fid: u32 = 0;
    let mut sent: u64 = 0;
    let mut ft = Instant::now();
    let mut la = Instant::now();
    let mut lc = Instant::now();
    let fi = Duration::from_micros(16667);
    let mut rb = vec![0u8; 1_048_576];
    let mut crypto_exchanged = false;

    eprintln!("[HOST] Screen: {}x{} | Codec: H.264 | DXGI Capture", sw, sh);

    while !stop.load(Ordering::Relaxed) {
        let fs2 = Instant::now();
        loop {
            match net.try_receive(&mut rb) {
                Ok(Some((h, o, from))) => {
                    let p_end = o + h.payload_size as usize;
                    let p = if p_end <= rb.len() { &rb[o..p_end] } else { &rb[o..] };
                    match MsgType::from_u8(h.msg_type) {
                        Some(MsgType::Handshake) => {
                            if let Some(hs) = bytes_to_struct::<HandshakeMsg>(p) {
                                let hn = hs.hostname_str().to_string();
                                let already_connected = con.load(Ordering::Relaxed);

                                net.set_target(from);

                                if !already_connected {
                                    eprintln!("[HOST] Handshake from {}", hn);
                                    *cn.lock().unwrap() = hn;
                                    let pub_key = net.crypto().generate_keypair();
                                    let key_msg = CryptoKeyExchangeMsg { public_key: pub_key };
                                    let _ = net.send_msg(MsgType::CryptoKeyExchange, struct_to_bytes(&key_msg));
                                    let a = HandshakeAckMsg::accept(1, PermFlag::ALL);
                                    let _ = net.send_msg(MsgType::HandshakeAck, struct_to_bytes(&a));
                                    con.store(true, Ordering::Relaxed);
                                    eprintln!("[HOST] Connected! Starting H.264 stream...");
                                } else {
                                    let a = HandshakeAckMsg::accept(1, PermFlag::ALL);
                                    let _ = net.send_msg(MsgType::HandshakeAck, struct_to_bytes(&a));
                                }
                            }
                        }
                        Some(MsgType::CryptoKeyExchange) => {
                            if let Some(km) = bytes_to_struct::<CryptoKeyExchangeMsg>(p) {
                                net.crypto().compute_shared_secret(&km.public_key);
                                net.set_encrypted(true);
                                crypto_exchanged = true;
                                eprintln!("[HOST] Encryption: AES-256-GCM");
                            }
                        }
                        Some(MsgType::InputMouse) => {
                            if let Some(m) = bytes_to_struct::<InputMouseMsg>(p) { handler.handle_mouse(&m); }
                        }
                        Some(MsgType::InputKey) => {
                            if let Some(k) = bytes_to_struct::<InputKeyMsg>(p) { handler.handle_key(&k); }
                        }
                        Some(MsgType::InputGamepad) => {
                            eprintln!("[HOST] Gamepad input received (no GUI handler)");
                        }
                        Some(MsgType::ClipboardData) => {
                            if let Some(cm) = bytes_to_struct::<ClipboardMsg>(p) {
                                if cm.data_size > 0 {
                                    let data_start = std::mem::size_of::<ClipboardMsg>();
                                    let data_end = data_start + cm.data_size as usize;
                                    if data_end <= p.len() {
                                        if let Ok(text) = std::str::from_utf8(&p[data_start..data_end]) {
                                            clipboard.set_content(text);
                                        }
                                    }
                                }
                            }
                        }
                        Some(MsgType::FrameKeyRequest) => {
                            encoder.request_keyframe();
                        }
                        Some(MsgType::Disconnect) => {
                            eprintln!("[HOST] Client disconnected");
                            con.store(false, Ordering::Relaxed);
                            cn.lock().unwrap().clear();
                            crypto_exchanged = false;
                        }
                        Some(MsgType::KeepAlive) => { let _ = net.send_msg(MsgType::KeepAlive, p); }
                        _ => {}
                    }
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }

        if con.load(Ordering::Relaxed) {
            if let Some(ref a) = audio {
                if la.elapsed().as_millis() >= 20 {
                    let encoded = a.drain_opus_like();
                    if !encoded.is_empty() {
                        let ad = AudioDataMsg {
                            sample_rate: a.sample_rate(),
                            channels: a.channels(),
                            samples_count: 0,
                            codec: 0,
                            _reserved: [0u8; 3],
                        };
                        let ab = struct_to_bytes(&ad);
                        let mut ap = Vec::with_capacity(ab.len() + encoded.len());
                        ap.extend_from_slice(ab);
                        ap.extend_from_slice(&encoded);
                        let _ = net.send_msg(MsgType::AudioData, &ap);
                    }
                    la = Instant::now();
                }
            }

            if lc.elapsed().as_millis() >= 500 {
                if let Some(text) = clipboard.has_changed() {
                    let text_bytes = text.as_bytes();
                    let cm = ClipboardMsg { data_type: 1, data_size: text_bytes.len() as u32 };
                    let cm_bytes = struct_to_bytes(&cm);
                    let mut payload = Vec::with_capacity(cm_bytes.len() + text_bytes.len());
                    payload.extend_from_slice(cm_bytes);
                    payload.extend_from_slice(text_bytes);
                    let _ = net.send_msg(MsgType::ClipboardData, &payload);
                }
                lc = Instant::now();
            }

            if let Some(ref quality) = congestion.should_adjust() {
                let adj = QualityAdjustMsg {
                    quality: quality.quality,
                    fps_cap: quality.fps_cap,
                    bitrate_kbps: quality.bitrate_kbps,
                };
                let _ = net.send_msg(MsgType::QualityAdjust, struct_to_bytes(&adj));
            }

            let current_monitor = *monitor_idx.lock().unwrap();
            if current_monitor != cap.active_monitor() {
                cap.select_monitor(current_monitor);
                if let Ok(enc) = H264Encoder::new(cap.width(), cap.height()) {
                    encoder = enc;
                }
            }

            let raw_w = cap.width();
            let raw_h = cap.height();
            if let Some(raw_data) = cap.capture() {
                let raw_data = raw_data.to_vec();
                fid += 1;
                match encoder.encode(&raw_data, raw_w, raw_h) {
                    Some(encoded) => {
                        let t = encoded.data.len();
                        let fr = (t + MAX_FRAGMENT_SIZE - 1) / MAX_FRAGMENT_SIZE;
                        let fss = FrameStartMsg {
                            frame_id: fid,
                            width: encoded.width,
                            height: encoded.height,
                            total_size: t as u32,
                            total_fragments: fr as u32,
                            pixel_format: 0,
                            codec: VideoCodec::H264 as u8,
                            is_keyframe: if encoded.is_keyframe { 1 } else { 0 },
                            _reserved: 0,
                            timestamp_us: encoded.timestamp_us,
                        };
                        if let Err(e) = net.send_msg(MsgType::FrameStart, struct_to_bytes(&fss)) {
                            eprintln!("[HOST] FrameStart error: {}", e);
                        }
                        for (i, ch) in encoded.data.chunks(MAX_FRAGMENT_SIZE).enumerate() {
                            if let Err(e) = net.send_frame_fragment(fid, i as u16, fr as u16, ch) {
                                eprintln!("[HOST] Fragment error: {}", e);
                                break;
                            }
                        }
                        sent += 1;
                        congestion.on_frame_sent(fid, t as u64);
                    }
                    None => {
                        eprintln!("[HOST] Encode failed for frame {}", fid);
                    }
                }
            }
        } else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }

        if ft.elapsed().as_secs() >= 1 {
            let fps_val = sent as f64 / ft.elapsed().as_secs_f64();
            let _ = fps_tx.send(fps_val);
            sent = 0;
            ft = Instant::now();
        }
        let e = fs2.elapsed();
        let quality = congestion.get_quality();
        let target = Duration::from_micros(1_000_000 / quality.fps_cap as u64);
        if e < target { std::thread::sleep(target - e); }
    }

    eprintln!("[HOST] Capture thread stopped");
}

fn update_tex(ctx: &egui::Context, tex: &mut Option<egui::TextureHandle>, data: &[u8], w: u32, h: u32) {
    let rgba: Vec<u8> = data.chunks(4).flat_map(|c| [c[2], c[1], c[0], 255]).collect();
    let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
    match tex {
        Some(t) => t.set(img, egui::TextureOptions::LINEAR),
        None => { *tex = Some(ctx.load_texture("stream", img, egui::TextureOptions::LINEAR)); }
    }
}

fn poll_pad(net: &Network) {
    unsafe {
        let mut s: XINPUT_STATE = std::mem::zeroed();
        if XInputGetState(0, &mut s) == 0 {
            let p = InputGamepadMsg {
                pad_id: 0,
                buttons: s.Gamepad.wButtons,
                left_thumb_x: s.Gamepad.sThumbLX,
                left_thumb_y: s.Gamepad.sThumbLY,
                right_thumb_x: s.Gamepad.sThumbRX,
                right_thumb_y: s.Gamepad.sThumbRY,
                left_trigger: s.Gamepad.bLeftTrigger,
                right_trigger: s.Gamepad.bRightTrigger,
            };
            let _ = net.send_msg(MsgType::InputGamepad, struct_to_bytes(&p));
        }
    }
}

fn key2vk(k: egui::Key) -> Option<u16> {
    match k {
        egui::Key::A=>Some(0x41),egui::Key::B=>Some(0x42),egui::Key::C=>Some(0x43),egui::Key::D=>Some(0x44),egui::Key::E=>Some(0x45),egui::Key::F=>Some(0x46),egui::Key::G=>Some(0x47),egui::Key::H=>Some(0x48),egui::Key::I=>Some(0x49),egui::Key::J=>Some(0x4A),egui::Key::K=>Some(0x4B),egui::Key::L=>Some(0x4C),egui::Key::M=>Some(0x4D),egui::Key::N=>Some(0x4E),egui::Key::O=>Some(0x4F),egui::Key::P=>Some(0x50),egui::Key::Q=>Some(0x51),egui::Key::R=>Some(0x52),egui::Key::S=>Some(0x53),egui::Key::T=>Some(0x54),egui::Key::U=>Some(0x55),egui::Key::V=>Some(0x56),egui::Key::W=>Some(0x57),egui::Key::X=>Some(0x58),egui::Key::Y=>Some(0x59),egui::Key::Z=>Some(0x5A),
        egui::Key::Num0=>Some(0x30),egui::Key::Num1=>Some(0x31),egui::Key::Num2=>Some(0x32),egui::Key::Num3=>Some(0x33),egui::Key::Num4=>Some(0x34),egui::Key::Num5=>Some(0x35),egui::Key::Num6=>Some(0x36),egui::Key::Num7=>Some(0x37),egui::Key::Num8=>Some(0x38),egui::Key::Num9=>Some(0x39),
        egui::Key::ArrowUp=>Some(0x26),egui::Key::ArrowDown=>Some(0x28),egui::Key::ArrowLeft=>Some(0x25),egui::Key::ArrowRight=>Some(0x27),
        egui::Key::Space=>Some(0x20),egui::Key::Enter=>Some(0x0D),egui::Key::Tab=>Some(0x09),egui::Key::Escape=>Some(0x1B),egui::Key::Backspace=>Some(0x08),egui::Key::Delete=>Some(0x2E),
        egui::Key::F1=>Some(0x70),egui::Key::F2=>Some(0x71),egui::Key::F3=>Some(0x72),egui::Key::F4=>Some(0x73),egui::Key::F5=>Some(0x74),egui::Key::F6=>Some(0x75),egui::Key::F7=>Some(0x76),egui::Key::F8=>Some(0x77),egui::Key::F9=>Some(0x78),egui::Key::F10=>Some(0x79),egui::Key::F11=>Some(0x7A),egui::Key::F12=>Some(0x7B),
        _ => None,
    }
}

fn ext(vk: u16) -> bool {
    matches!(vk, 0x25|0x26|0x27|0x28|0x2D|0x2E|0x5B|0x5C|0x21|0x22|0x23|0x24|0x0D)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        match self.mode {
            Mode::Select => self.render_select(ctx),
            Mode::Host => self.render_host(ctx),
            Mode::Client => { self.process_client(ctx); self.render_client(ctx); }
        }
        ctx.request_repaint();
    }
}

fn main() -> eframe::Result<()> {
    env_logger::init();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([800.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native("Gaming Enjoy", options, Box::new(|cc| {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        Ok(Box::new(App::new(cc)))
    }))
}
