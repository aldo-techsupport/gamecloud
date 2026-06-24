use std::net::{UdpSocket, SocketAddr, ToSocketAddrs};
use std::sync::Arc;
use parking_lot::Mutex;
use super::protocol::*;
use super::crypto::CryptoManager;
use super::congestion::CongestionController;

pub struct Network {
    socket: UdpSocket,
    target: Arc<Mutex<Option<SocketAddr>>>,
    sequence: Arc<Mutex<u32>>,
    crypto: CryptoManager,
    congestion: Arc<Mutex<CongestionController>>,
    encrypted: Arc<Mutex<bool>>,
}

impl Network {
    pub fn bind(port: u16) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(("0.0.0.0", port))?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            target: Arc::new(Mutex::new(None)),
            sequence: Arc::new(Mutex::new(0)),
            crypto: CryptoManager::new(),
            congestion: Arc::new(Mutex::new(CongestionController::new())),
            encrypted: Arc::new(Mutex::new(false)),
        })
    }

    pub fn set_target(&self, addr: SocketAddr) {
        *self.target.lock() = Some(addr);
    }

    pub fn set_target_str(&self, ip: &str, port: u16) -> std::io::Result<()> {
        let addr = format!("{}:{}", ip, port).to_socket_addrs()?
            .find(|a| a.is_ipv4())
            .ok_or(std::io::Error::new(std::io::ErrorKind::NotFound, "No IPv4"))?;
        self.set_target(addr);
        Ok(())
    }

    pub fn next_seq(&self) -> u32 {
        let mut seq = self.sequence.lock();
        let v = *seq;
        *seq = v.wrapping_add(1);
        v
    }

    pub fn send_msg(&self, msg_type: MsgType, payload: &[u8]) -> std::io::Result<usize> {
        let target = self.target.lock()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotConnected, "No target"))?;
        let seq = self.next_seq();

        let (final_payload, encrypted) = if *self.encrypted.lock() && self.crypto.is_ready() {
            if let Some(enc) = self.crypto.encrypt(payload) {
                (enc, true)
            } else {
                (payload.to_vec(), false)
            }
        } else {
            (payload.to_vec(), false)
        };

        let header = if encrypted {
            MsgHeader::new_encrypted(msg_type, seq, final_payload.len() as u32)
        } else {
            MsgHeader::new(msg_type, seq, final_payload.len() as u32)
        };

        let hb = header.to_bytes();
        let mut buf = Vec::with_capacity(MsgHeader::SIZE + final_payload.len());
        buf.extend_from_slice(&hb);
        buf.extend_from_slice(&final_payload);
        let size = self.socket.send_to(&buf, target)?;

        self.congestion.lock().on_frame_sent(seq, size as u64);

        Ok(size)
    }

    pub fn send_frame_fragment(&self, frame_id: u32, frag_idx: u16, total_frags: u16, data: &[u8]) -> std::io::Result<usize> {
        let target = self.target.lock()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotConnected, "No target"))?;
        let fdm = FrameDataMsg { frame_id, fragment_idx: frag_idx, total_fragments: total_frags, data_size: data.len() as u32 };
        let fb = struct_to_bytes(&fdm);
        let seq = self.next_seq();
        let ps = fb.len() + data.len();
        let header = MsgHeader::new(MsgType::FrameData, seq, ps as u32);
        let hb = header.to_bytes();
        let mut buf = Vec::with_capacity(MsgHeader::SIZE + ps);
        buf.extend_from_slice(&hb);
        buf.extend_from_slice(fb);
        buf.extend_from_slice(data);
        self.socket.send_to(&buf, target)
    }

    pub fn try_receive(&self, buf: &mut [u8]) -> std::io::Result<Option<(MsgHeader, usize, SocketAddr)>> {
        match self.socket.recv_from(buf) {
            Ok((len, from)) => {
                if len < MsgHeader::SIZE { return Ok(None); }
                match MsgHeader::from_bytes(&buf[..MsgHeader::SIZE]) {
                    Some(mut h) => {
                        if h.is_encrypted == 1 {
                            if !self.crypto.is_ready() {
                                return Ok(None);
                            }
                            let enc_end = MsgHeader::SIZE + h.payload_size as usize;
                            if enc_end > len { return Ok(None); }
                            let enc_data = &buf[MsgHeader::SIZE..enc_end];
                            if let Some(decrypted) = self.crypto.decrypt(enc_data) {
                                let dec_len = decrypted.len();
                                h.payload_size = dec_len as u32;
                                buf[MsgHeader::SIZE..MsgHeader::SIZE + dec_len].copy_from_slice(&decrypted);
                                return Ok(Some((h, MsgHeader::SIZE, from)));
                            }
                            return Ok(None);
                        }
                        Ok(Some((h, MsgHeader::SIZE, from)))
                    }
                    None => Ok(None),
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn crypto(&self) -> &CryptoManager {
        &self.crypto
    }

    pub fn set_encrypted(&self, encrypted: bool) {
        *self.encrypted.lock() = encrypted;
    }

    pub fn is_encrypted(&self) -> bool {
        *self.encrypted.lock()
    }

    pub fn congestion(&self) -> &Arc<Mutex<CongestionController>> {
        &self.congestion
    }

    pub fn local_ip() -> String {
        if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
            if socket.connect("8.8.8.8:80").is_ok() {
                if let Ok(addr) = socket.local_addr() { return addr.ip().to_string(); }
            }
        }
        "127.0.0.1".to_string()
    }
}

impl Clone for Network {
    fn clone(&self) -> Self {
        Self {
            socket: self.socket.try_clone().unwrap(),
            target: self.target.clone(),
            sequence: self.sequence.clone(),
            crypto: self.crypto.clone(),
            congestion: self.congestion.clone(),
            encrypted: self.encrypted.clone(),
        }
    }
}
