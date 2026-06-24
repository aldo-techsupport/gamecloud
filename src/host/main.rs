mod input;

use gaming_enjoy::common::protocol::*;
use gaming_enjoy::common::network::Network;
use gaming_enjoy::common::discovery::DiscoveryServer;
use gaming_enjoy::common::audio::AudioCapture;
use gaming_enjoy::common::capture::MultiMonitorCapture;
use gaming_enjoy::common::encoder::H264Encoder;
use gaming_enjoy::common::clipboard::ClipboardSync;
use gaming_enjoy::common::file_transfer::FileTransferManager;
use gaming_enjoy::common::congestion::CongestionController;
use input::InputHandler;

fn main() {
    println!(r#"
  ╔═══════════════════════════════════════╗
  ║     Gaming Enjoy - Host Mode          ║
  ║  LAN Remote Desktop & Game Streaming  ║
  ╚═══════════════════════════════════════╝
"#);

    env_logger::init();

    let args: Vec<String> = std::env::args().collect();
    let mut port = DEFAULT_PORT;
    let mut monitor_idx = 0u32;
    for i in 0..args.len() {
        if args[i] == "--port" && i + 1 < args.len() {
            port = args[i + 1].parse().unwrap_or(DEFAULT_PORT);
        }
        if args[i] == "--monitor" && i + 1 < args.len() {
            monitor_idx = args[i + 1].parse().unwrap_or(0);
        }
    }

    let net = match Network::bind(port) {
        Ok(n) => n,
        Err(e) => { eprintln!("[HOST] Bind: {}", e); return; }
    };
    println!("[HOST] Port: {} | IP: {}", port, Network::local_ip());

    let hostname = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Host".to_string());

    let mut capture = match MultiMonitorCapture::new() {
        Ok(c) => {
            println!("[HOST] DXGI capture initialized | Monitors: {}", c.monitor_count());
            for m in c.monitors() {
                println!("  [{}] {} {}x{} {}", m.index, m.name, m.width, m.height,
                    if m.is_primary { "(primary)" } else { "" });
            }
            c
        }
        Err(e) => {
            eprintln!("[HOST] DXGI capture failed: {}. Falling back to GDI.", e);
            return;
        }
    };

    capture.select_monitor(monitor_idx as usize);
    let (sw, sh) = (capture.width(), capture.height());

    let mut encoder = match H264Encoder::new(sw, sh) {
        Ok(e) => {
            println!("[HOST] H.264 encoder initialized ({}x{})", sw, sh);
            e
        }
        Err(e) => {
            eprintln!("[HOST] H.264 encoder failed: {}", e);
            return;
        }
    };

    let _discovery = DiscoveryServer::start(port, &hostname, sw, sh);
    let audio = AudioCapture::new().ok();
    let handler = InputHandler::new(sw, sh);
    let clipboard = ClipboardSync::new();
    let file_transfer = FileTransferManager::new();
    let mut congestion = CongestionController::new();

    println!("[HOST] Screen: {}x{} | Codec: H.264 | Encryption: AES-256-GCM", sw, sh);
    println!("[HOST] Waiting for client...\n");

    let mut connected = false;
    let mut frame_id: u32 = 0;
    let mut frames_sent: u64 = 0;
    let mut fps_timer = std::time::Instant::now();
    let mut recv_buf = vec![0u8; 1_048_576];
    let frame_interval = std::time::Duration::from_micros(16667);
    let mut last_audio = std::time::Instant::now();
    let mut last_clipboard = std::time::Instant::now();
    let mut keyframe_interval = 0u32;
    let mut crypto_exchanged = false;

    loop {
        let frame_start = std::time::Instant::now();

        loop {
            match net.try_receive(&mut recv_buf) {
                Ok(Some((header, po, from))) => {
                    let payload_end = po + header.payload_size as usize;
                    let payload = if payload_end <= recv_buf.len() { &recv_buf[po..payload_end] } else { &recv_buf[po..] };
                    match MsgType::from_u8(header.msg_type) {
                        Some(MsgType::Handshake) => {
                            if let Some(hs) = bytes_to_struct::<HandshakeMsg>(payload) {
                                let hn = hs.hostname_str().to_string();
                                let cw = hs.screen_width;
                                let ch = hs.screen_height;

                                net.set_target(from);

                                if !connected {
                                    println!("[HOST] Client: {} ({}x{})", hn, cw, ch);
                                    let pub_key = net.crypto().generate_keypair();
                                    let key_msg = CryptoKeyExchangeMsg { public_key: pub_key };
                                    let _ = net.send_msg(MsgType::CryptoKeyExchange, struct_to_bytes(&key_msg));
                                    let ack = HandshakeAckMsg::accept(1, PermFlag::ALL);
                                    let _ = net.send_msg(MsgType::HandshakeAck, struct_to_bytes(&ack));
                                    connected = true;
                                    crypto_exchanged = false;
                                } else {
                                    let ack = HandshakeAckMsg::accept(1, PermFlag::ALL);
                                    let _ = net.send_msg(MsgType::HandshakeAck, struct_to_bytes(&ack));
                                }
                            }
                        }
                        Some(MsgType::CryptoKeyExchange) => {
                            if let Some(km) = bytes_to_struct::<CryptoKeyExchangeMsg>(payload) {
                                net.crypto().compute_shared_secret(&km.public_key);
                                net.set_encrypted(true);
                                crypto_exchanged = true;
                                println!("[HOST] Encryption established (AES-256-GCM)");
                            }
                        }
                        Some(MsgType::CryptoKeyAck) => {
                            if !crypto_exchanged {
                                if let Some(km) = bytes_to_struct::<CryptoKeyExchangeMsg>(payload) {
                                    net.crypto().compute_shared_secret(&km.public_key);
                                    net.set_encrypted(true);
                                    crypto_exchanged = true;
                                    println!("[HOST] Encryption established (AES-256-GCM)");
                                }
                            }
                        }
                        Some(MsgType::InputMouse) => {
                            if let Some(m) = bytes_to_struct::<InputMouseMsg>(payload) {
                                handler.handle_mouse(&m);
                            }
                        }
                        Some(MsgType::InputKey) => {
                            if let Some(k) = bytes_to_struct::<InputKeyMsg>(payload) {
                                handler.handle_key(&k);
                            }
                        }
                        Some(MsgType::InputGamepad) => {
                            if let Some(g) = bytes_to_struct::<InputGamepadMsg>(payload) {
                                handler.handle_gamepad(&g);
                            }
                        }
                        Some(MsgType::ClipboardData) => {
                            if let Some(cm) = bytes_to_struct::<ClipboardMsg>(payload) {
                                if cm.data_size > 0 {
                                    let data_start = std::mem::size_of::<ClipboardMsg>();
                                    let data_end = data_start + cm.data_size as usize;
                                    if data_end <= payload.len() {
                                        if let Ok(text) = std::str::from_utf8(&payload[data_start..data_end]) {
                                            clipboard.set_content(text);
                                        }
                                    }
                                }
                            }
                        }
                        Some(MsgType::FrameAck) => {
                            if let Some(ack) = bytes_to_struct::<FrameAckMsg>(payload) {
                                congestion.on_frame_ack(ack.frame_id);
                            }
                        }
                        Some(MsgType::FrameKeyRequest) => {
                            encoder.request_keyframe();
                            keyframe_interval = 0;
                        }
                        Some(MsgType::CongestionReport) => {
                            if let Some(cr) = bytes_to_struct::<CongestionReportMsg>(payload) {
                                congestion.on_congestion_report(cr.rtt_us, cr.lost_frames, cr.bandwidth_kbps);
                            }
                        }
                        Some(MsgType::FileTransferRequest) => {
                            if let Some(req) = bytes_to_struct::<FileTransferRequestMsg>(payload) {
                                let name_end = req.file_name.iter().position(|&b| b == 0).unwrap_or(256);
                                let name = String::from_utf8_lossy(&req.file_name[..name_end]).to_string();
                                let fsize = req.file_size;
                                println!("[HOST] File transfer request: {} ({} bytes)", name, fsize);
                            }
                        }
                        Some(MsgType::MonitorSelect) => {
                            if let Some(ms) = bytes_to_struct::<MonitorSelectMsg>(payload) {
                                if capture.select_monitor(ms.monitor_index as usize) {
                                    println!("[HOST] Switched to monitor {}", ms.monitor_index);
                                    if let Ok(enc) = H264Encoder::new(capture.width(), capture.height()) {
                                        encoder = enc;
                                    }
                                }
                            }
                        }
                        Some(MsgType::Disconnect) => {
                            println!("[HOST] Disconnected");
                            connected = false;
                            crypto_exchanged = false;
                        }
                        Some(MsgType::KeepAlive) => {
                            let _ = net.send_msg(MsgType::KeepAlive, payload);
                        }
                        _ => {}
                    }
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }

        if !connected {
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        }

        if let Some(ref a) = audio {
            if last_audio.elapsed().as_millis() >= 20 {
                let encoded = a.drain_opus_like();
                if !encoded.is_empty() {
                    let ad = AudioDataMsg {
                        sample_rate: a.sample_rate(),
                        channels: a.channels(),
                        samples_count: 0,
                        codec: 0,
                        _reserved: [0u8; 3],
                    };
                    let ad_bytes = struct_to_bytes(&ad);
                    let mut ap = Vec::with_capacity(ad_bytes.len() + encoded.len());
                    ap.extend_from_slice(ad_bytes);
                    ap.extend_from_slice(&encoded);
                    let _ = net.send_msg(MsgType::AudioData, &ap);
                }
                last_audio = std::time::Instant::now();
            }
        }

        if last_clipboard.elapsed().as_millis() >= 500 {
            if let Some(text) = clipboard.has_changed() {
                let text_bytes = text.as_bytes();
                let cm = ClipboardMsg {
                    data_type: 1,
                    data_size: text_bytes.len() as u32,
                };
                let cm_bytes = struct_to_bytes(&cm);
                let mut payload = Vec::with_capacity(cm_bytes.len() + text_bytes.len());
                payload.extend_from_slice(cm_bytes);
                payload.extend_from_slice(text_bytes);
                let _ = net.send_msg(MsgType::ClipboardData, &payload);
            }
            last_clipboard = std::time::Instant::now();
        }

        if let Some(ref quality) = congestion.should_adjust() {
            let adj = QualityAdjustMsg {
                quality: quality.quality,
                fps_cap: quality.fps_cap,
                bitrate_kbps: quality.bitrate_kbps,
            };
            let _ = net.send_msg(MsgType::QualityAdjust, struct_to_bytes(&adj));
        }

        if let Some(raw_frame) = capture.capture() {
            frame_id += 1;
            keyframe_interval += 1;

            match encoder.encode(raw_frame, sw, sh) {
                Some(encoded) => {
                    let total = encoded.data.len();
                    let frags = (total + MAX_FRAGMENT_SIZE - 1) / MAX_FRAGMENT_SIZE;
                    let fs = FrameStartMsg {
                        frame_id,
                        width: encoded.width,
                        height: encoded.height,
                        total_size: total as u32,
                        total_fragments: frags as u32,
                        pixel_format: 0,
                        codec: VideoCodec::H264 as u8,
                        is_keyframe: if encoded.is_keyframe { 1 } else { 0 },
                        _reserved: 0,
                        timestamp_us: encoded.timestamp_us,
                    };
                    let _ = net.send_msg(MsgType::FrameStart, struct_to_bytes(&fs));
                    for (i, chunk) in encoded.data.chunks(MAX_FRAGMENT_SIZE).enumerate() {
                        let _ = net.send_frame_fragment(frame_id, i as u16, frags as u16, chunk);
                    }
                    frames_sent += 1;
                }
                None => {
                    eprintln!("[HOST] Encode failed for frame {}", frame_id);
                }
            }
        }

        let now = std::time::Instant::now();
        if now.duration_since(fps_timer).as_secs() >= 5 {
            let fps = frames_sent as f64 / now.duration_since(fps_timer).as_secs_f64();
            let stats = congestion.get_stats();
            println!("[HOST] FPS: {:.1} | {}x{} | RTT: {}ms | Loss: {:.1}% | BW: {}kbps",
                fps, sw, sh, stats.rtt_us / 1000, stats.packet_loss_pct, stats.bandwidth_kbps);
            frames_sent = 0;
            fps_timer = now;
        }

        let e = frame_start.elapsed();
        let quality = congestion.get_quality();
        let target_interval = std::time::Duration::from_micros(1_000_000 / quality.fps_cap as u64);
        if e < target_interval { std::thread::sleep(target_interval - e); }
    }
}
