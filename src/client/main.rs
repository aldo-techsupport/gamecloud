mod viewer;
mod input;

use gaming_enjoy::common::protocol::*;
use gaming_enjoy::common::network::Network;
use gaming_enjoy::common::discovery::DiscoveryClient;
use gaming_enjoy::common::audio::AudioManager;
use gaming_enjoy::common::encoder::H264Decoder;
use gaming_enjoy::common::clipboard::ClipboardSync;
use gaming_enjoy::common::file_transfer::FileTransferManager;
use gaming_enjoy::common::congestion::CongestionController;
use viewer::Viewer;
use input::InputCapture;
use std::collections::HashMap;

fn main() {
    println!(r#"
  ╔═══════════════════════════════════════╗
  ║    Gaming Enjoy - Client Mode         ║
  ║  LAN Remote Desktop & Game Streaming  ║
  ╚═══════════════════════════════════════╝
"#);

    env_logger::init();

    let args: Vec<String> = std::env::args().collect();
    let mut host_ip = String::new();
    let mut port = DEFAULT_PORT;

    for i in 0..args.len() {
        if args[i] == "--host" && i + 1 < args.len() { host_ip = args[i + 1].clone(); }
        else if args[i] == "--port" && i + 1 < args.len() { port = args[i + 1].parse().unwrap_or(DEFAULT_PORT); }
    }

    if host_ip.is_empty() {
        println!("[CLIENT] Scanning LAN for hosts...");
        let discovery = DiscoveryClient::start();
        std::thread::sleep(std::time::Duration::from_secs(3));

        let hosts = discovery.get_hosts();
        discovery.stop();

        if hosts.is_empty() {
            println!("No hosts found. Enter host IP manually: ");
            std::io::stdin().read_line(&mut host_ip).expect("read");
            host_ip = host_ip.trim().to_string();
        } else {
            println!("\nAvailable hosts:");
            for (i, h) in hosts.iter().enumerate() {
                println!("  [{}] {} ({}) {}x{}", i + 1, h.hostname, h.ip, h.screen_w, h.screen_h);
            }
            println!("\nSelect host (number) or enter IP: ");
            let mut choice = String::new();
            std::io::stdin().read_line(&mut choice).expect("read");
            let choice = choice.trim();
            if let Ok(idx) = choice.parse::<usize>() {
                if idx > 0 && idx <= hosts.len() {
                    host_ip = hosts[idx - 1].ip.clone();
                    port = hosts[idx - 1].port;
                }
            } else {
                host_ip = choice.to_string();
            }
        }
    }

    if host_ip.is_empty() { eprintln!("[CLIENT] No host specified"); return; }

    let net = match Network::bind(0) { Ok(n) => n, Err(e) => { eprintln!("[CLIENT] Network: {}", e); return; } };
    if let Err(e) = net.set_target_str(&host_ip, port) { eprintln!("[CLIENT] Resolve: {}", e); return; }

    println!("[CLIENT] Connecting to {}:{}...", host_ip, port);

    let pub_key = net.crypto().generate_keypair();
    let key_msg = CryptoKeyExchangeMsg { public_key: pub_key };

    let hs = HandshakeMsg::new(0, 0);
    let _ = net.send_msg(MsgType::Handshake, struct_to_bytes(&hs));
    let _ = net.send_msg(MsgType::CryptoKeyExchange, struct_to_bytes(&key_msg));

    let mut recv_buf = vec![0u8; 1_048_576];
    let connect_start = std::time::Instant::now();
    let mut connected = false;
    let mut crypto_ready = false;
    let mut last_handshake = std::time::Instant::now() - std::time::Duration::from_secs(2);

    while !connected {
        if connect_start.elapsed().as_secs() > 15 { eprintln!("[CLIENT] Connection timeout"); return; }

        if last_handshake.elapsed().as_secs() >= 2 {
            let _ = net.send_msg(MsgType::Handshake, struct_to_bytes(&hs));
            let _ = net.send_msg(MsgType::CryptoKeyExchange, struct_to_bytes(&key_msg));
            last_handshake = std::time::Instant::now();
        }

        match net.try_receive(&mut recv_buf) {
            Ok(Some((header, offset, _))) => {
                let payload_end = offset + header.payload_size as usize;
                let payload = if payload_end <= recv_buf.len() { &recv_buf[offset..payload_end] } else { &recv_buf[offset..] };
                match MsgType::from_u8(header.msg_type) {
                    Some(MsgType::HandshakeAck) => {
                        if let Some(ack) = bytes_to_struct::<HandshakeAckMsg>(payload) {
                            if ack.accepted {
                                let sid = ack.session_id;
                                println!("[CLIENT] Connected! Session: {}", sid);
                                connected = true;
                            } else {
                                eprintln!("[CLIENT] Rejected");
                                return;
                            }
                        }
                    }
                    Some(MsgType::CryptoKeyExchange) => {
                        if let Some(km) = bytes_to_struct::<CryptoKeyExchangeMsg>(payload) {
                            net.crypto().compute_shared_secret(&km.public_key);
                            net.set_encrypted(true);
                            crypto_ready = true;
                            println!("[CLIENT] Encryption established (AES-256-GCM)");
                        }
                    }
                    _ => {}
                }
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(100)),
        }
    }

    println!("[CLIENT] Waiting for stream...");
    let mut host_w: u32 = 0;
    let mut host_h: u32 = 0;
    let mut use_h264 = true;
    let stream_wait_start = std::time::Instant::now();
    while host_w == 0 {
        if stream_wait_start.elapsed().as_secs() > 30 {
            eprintln!("[CLIENT] Timeout waiting for stream data");
            return;
        }
        match net.try_receive(&mut recv_buf) {
            Ok(Some((header, offset, _))) => {
                let payload_end = offset + header.payload_size as usize;
                let payload = if payload_end <= recv_buf.len() { &recv_buf[offset..payload_end] } else { &recv_buf[offset..] };
                if let Some(MsgType::FrameStart) = MsgType::from_u8(header.msg_type) {
                    if let Some(fs) = bytes_to_struct::<FrameStartMsg>(payload) {
                        host_w = fs.width;
                        host_h = fs.height;
                        use_h264 = fs.codec == VideoCodec::H264 as u8;
                    }
                }
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
            Err(_) => {}
        }
    }
    println!("[CLIENT] Stream: {}x{} | Codec: {}", host_w, host_h, if use_h264 { "H.264" } else { "Raw" });

    let mut decoder = if use_h264 {
        match H264Decoder::new() {
            Ok(d) => { println!("[CLIENT] H.264 decoder initialized"); Some(d) }
            Err(e) => { eprintln!("[CLIENT] H.264 decoder failed: {}", e); None }
        }
    } else {
        None
    };

    let audio_manager = match AudioManager::new_playback(48000, 2) {
        Ok(am) => { println!("[AUDIO] Playback started"); Some(am) }
        Err(e) => { eprintln!("[AUDIO] Playback unavailable: {}", e); None }
    };

    let viewer = match Viewer::new(&format!("Gaming Enjoy - {}", host_ip), host_w, host_h) {
        Some(v) => v,
        None => { eprintln!("[CLIENT] Window failed"); return; }
    };

    let mut input_capture = InputCapture::new(host_w, host_h);
    let clipboard = ClipboardSync::new();
    let _file_transfer = FileTransferManager::new();
    let mut congestion = CongestionController::new();

    println!("[CLIENT] Streaming started!\n");

    struct PendingFrame {
        data: Vec<u8>,
        width: u32,
        height: u32,
        total_fragments: u16,
        received: Vec<bool>,
        count: u16,
        codec: u8,
        is_keyframe: bool,
        timestamp_us: u64,
    }
    let mut pending: HashMap<u32, PendingFrame> = HashMap::new();
    let mut last_ka = std::time::Instant::now();
    let mut last_pad = std::time::Instant::now();
    let mut last_clipboard = std::time::Instant::now();
    let mut needs_keyframe = true;
    let mut frame_count: u64 = 0;
    let mut fps_timer = std::time::Instant::now();

    while viewer.is_running() {
        viewer.process_messages();

        loop {
            match net.try_receive(&mut recv_buf) {
            Ok(Some((header, offset, _))) => {
                let payload_end = offset + header.payload_size as usize;
                let payload = if payload_end <= recv_buf.len() { &recv_buf[offset..payload_end] } else { &recv_buf[offset..] };
                    match MsgType::from_u8(header.msg_type) {
                        Some(MsgType::FrameStart) => {
                            if let Some(fs) = bytes_to_struct::<FrameStartMsg>(payload) {
                                let total_size = fs.total_size as usize;
                                let total_frags = fs.total_fragments as usize;
                                if total_size == 0 || total_size > MAX_FRAME_SIZE || total_frags == 0 || total_frags > MAX_FRAGMENTS {
                                    continue;
                                }
                                if needs_keyframe && fs.is_keyframe == 0 {
                                    let _ = net.send_msg(MsgType::FrameKeyRequest, &[]);
                                    continue;
                                }
                                needs_keyframe = false;
                                pending.insert(fs.frame_id, PendingFrame {
                                    data: vec![0u8; total_size.min(MAX_FRAME_SIZE)],
                                    width: fs.width,
                                    height: fs.height,
                                    total_fragments: total_frags.min(MAX_FRAGMENTS) as u16,
                                    received: vec![false; total_frags.min(MAX_FRAGMENTS)],
                                    count: 0,
                                    codec: fs.codec,
                                    is_keyframe: fs.is_keyframe != 0,
                                    timestamp_us: fs.timestamp_us,
                                });
                            }
                        }
                        Some(MsgType::FrameData) => {
                            if let Some(fdm) = bytes_to_struct::<FrameDataMsg>(payload) {
                                let fid = fdm.frame_id;
                                let fidx = fdm.fragment_idx;
                                let dsz = fdm.data_size;
                                if let Some(pf) = pending.get_mut(&fid) {
                                    let data_start = offset + std::mem::size_of::<FrameDataMsg>();
                                    let data_end = data_start + dsz as usize;
                                    let max_end = offset + header.payload_size as usize;
                                    if data_end <= max_end && data_end <= recv_buf.len() {
                                        let frag_offset = fidx as usize * MAX_FRAGMENT_SIZE;
                                        let copy_len = dsz as usize;
                                        if frag_offset + copy_len <= pf.data.len() {
                                            pf.data[frag_offset..frag_offset + copy_len].copy_from_slice(&recv_buf[data_start..data_end]);
                                        }
                                        if !pf.received[fidx as usize] {
                                            pf.received[fidx as usize] = true;
                                            pf.count += 1;
                                        }
                                        if pf.count >= pf.total_fragments {
                                            if pf.codec == VideoCodec::H264 as u8 {
                                                if let Some(ref mut dec) = decoder {
                                                    if let Some(decoded) = dec.decode(&pf.data) {
                                                        viewer.update_frame(&decoded.data, decoded.width, decoded.height);
                                                        frame_count += 1;
                                                    }
                                                }
                                            } else {
                                                viewer.update_frame(&pf.data, pf.width, pf.height);
                                                frame_count += 1;
                                            }
                                            let ack = FrameAckMsg { frame_id: fid, rtt_us: 0 };
                                            let _ = net.send_msg(MsgType::FrameAck, struct_to_bytes(&ack));
                                            pending.remove(&fid);
                                        }
                                    }
                                }
                            }
                        }
                        Some(MsgType::AudioData) => {
                            if let Some(ref am) = audio_manager {
                                let ad_size = std::mem::size_of::<AudioDataMsg>();
                                if payload.len() > ad_size {
                                    am.feed_encoded(&payload[ad_size..]);
                                }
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
                        Some(MsgType::QualityAdjust) => {
                            if let Some(adj) = bytes_to_struct::<QualityAdjustMsg>(payload) {
                                let q = adj.quality;
                                let fps = adj.fps_cap;
                                let bw = adj.bitrate_kbps;
                                println!("[CLIENT] Quality adjusted: q={} fps={} bw={}kbps", q, fps, bw);
                            }
                        }
                        Some(MsgType::Disconnect) => {
                            println!("[CLIENT] Host disconnected");
                            return;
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

        input_capture.poll_and_send(&net, viewer.hwnd());
        if last_pad.elapsed().as_millis() >= 16 {
            input_capture.poll_gamepad(&net);
            last_pad = std::time::Instant::now();
        }

        if last_clipboard.elapsed().as_millis() >= 500 {
            if let Some(text) = clipboard.has_changed() {
                let text_bytes = text.as_bytes();
                let cm = ClipboardMsg { data_type: 1, data_size: text_bytes.len() as u32 };
                let cm_bytes = struct_to_bytes(&cm);
                let mut payload = Vec::with_capacity(cm_bytes.len() + text_bytes.len());
                payload.extend_from_slice(cm_bytes);
                payload.extend_from_slice(text_bytes);
                let _ = net.send_msg(MsgType::ClipboardData, &payload);
            }
            last_clipboard = std::time::Instant::now();
        }

        if last_ka.elapsed().as_secs() >= 3 {
            let ka = KeepAliveMsg {
                timestamp_us: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_micros() as u64,
            };
            let _ = net.send_msg(MsgType::KeepAlive, struct_to_bytes(&ka));
            last_ka = std::time::Instant::now();
        }

        let now = std::time::Instant::now();
        if now.duration_since(fps_timer).as_secs_f64() >= 1.0 {
            let fps = frame_count as f64 / now.duration_since(fps_timer).as_secs_f64();
            frame_count = 0;
            fps_timer = now;
        }

        std::thread::sleep(std::time::Duration::from_millis(1));
    }

    let disc = DisconnectMsg { reason: 0 };
    let _ = net.send_msg(MsgType::Disconnect, struct_to_bytes(&disc));
    println!("[CLIENT] Disconnected.");
}
