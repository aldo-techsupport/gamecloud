use std::sync::Arc;
use parking_lot::Mutex;

pub const MAGIC: u32 = 0x47453032;
pub const DEFAULT_PORT: u16 = 27015;
pub const MAX_FRAGMENT_SIZE: usize = 60000;
pub const MAX_FRAME_SIZE: usize = 50_000_000;
pub const MAX_FRAGMENTS: usize = 1000;
pub const PROTOCOL_VERSION: u32 = 2;

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MsgType {
    Handshake = 1,
    HandshakeAck = 2,
    Disconnect = 3,
    KeepAlive = 4,

    FrameStart = 10,
    FrameData = 11,
    FrameAck = 12,
    FrameKeyRequest = 13,

    InputMouse = 20,
    InputKey = 21,
    InputGamepad = 22,

    PermRequest = 30,
    PermResponse = 31,
    PermUpdate = 32,

    AudioData = 40,

    ClipboardData = 50,
    ClipboardRequest = 51,

    FileTransferRequest = 60,
    FileTransferData = 61,
    FileTransferAck = 62,
    FileTransferReject = 63,

    MonitorList = 70,
    MonitorSelect = 71,

    CryptoKeyExchange = 80,
    CryptoKeyAck = 81,

    CongestionReport = 90,
    QualityAdjust = 91,
}

impl MsgType {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Handshake),
            2 => Some(Self::HandshakeAck),
            3 => Some(Self::Disconnect),
            4 => Some(Self::KeepAlive),
            10 => Some(Self::FrameStart),
            11 => Some(Self::FrameData),
            12 => Some(Self::FrameAck),
            13 => Some(Self::FrameKeyRequest),
            20 => Some(Self::InputMouse),
            21 => Some(Self::InputKey),
            22 => Some(Self::InputGamepad),
            30 => Some(Self::PermRequest),
            31 => Some(Self::PermResponse),
            32 => Some(Self::PermUpdate),
            40 => Some(Self::AudioData),
            50 => Some(Self::ClipboardData),
            51 => Some(Self::ClipboardRequest),
            60 => Some(Self::FileTransferRequest),
            61 => Some(Self::FileTransferData),
            62 => Some(Self::FileTransferAck),
            63 => Some(Self::FileTransferReject),
            70 => Some(Self::MonitorList),
            71 => Some(Self::MonitorSelect),
            80 => Some(Self::CryptoKeyExchange),
            81 => Some(Self::CryptoKeyAck),
            90 => Some(Self::CongestionReport),
            91 => Some(Self::QualityAdjust),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PermFlag(pub u32);

impl PermFlag {
    pub const NONE: Self = Self(0);
    pub const MOUSE: Self = Self(1);
    pub const KEYBOARD: Self = Self(2);
    pub const GAMEPAD: Self = Self(4);
    pub const CLIPBOARD: Self = Self(8);
    pub const FILE_TRANSFER: Self = Self(16);
    pub const ALL: Self = Self(1 | 2 | 4 | 8 | 16);

    pub fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }
}

impl std::ops::BitOr for PermFlag {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self { Self(self.0 | rhs.0) }
}
impl std::ops::BitAnd for PermFlag {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self { Self(self.0 & rhs.0) }
}

#[repr(u8)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VideoCodec {
    RawBGRA = 0,
    H264 = 1,
    H265 = 2,
}

impl VideoCodec {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::RawBGRA),
            1 => Some(Self::H264),
            2 => Some(Self::H265),
            _ => None,
        }
    }
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MsgHeader {
    pub magic: u32,
    pub msg_type: u8,
    pub sequence: u32,
    pub payload_size: u32,
    pub is_encrypted: u8,
}

impl MsgHeader {
    pub const SIZE: usize = std::mem::size_of::<Self>();

    pub fn new(msg_type: MsgType, seq: u32, payload_size: u32) -> Self {
        Self {
            magic: MAGIC,
            msg_type: msg_type as u8,
            sequence: seq,
            payload_size,
            is_encrypted: 0,
        }
    }

    pub fn new_encrypted(msg_type: MsgType, seq: u32, payload_size: u32) -> Self {
        Self {
            magic: MAGIC,
            msg_type: msg_type as u8,
            sequence: seq,
            payload_size,
            is_encrypted: 1,
        }
    }

    pub fn validate(&self) -> bool {
        self.magic == MAGIC && self.payload_size <= 1_048_576
    }

    pub fn to_bytes(&self) -> [u8; Self::SIZE] {
        unsafe { std::mem::transmute(*self) }
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < Self::SIZE { return None; }
        let mut h = [0u8; Self::SIZE];
        h.copy_from_slice(&bytes[..Self::SIZE]);
        let hdr: Self = unsafe { std::mem::transmute(h) };
        if hdr.validate() { Some(hdr) } else { None }
    }
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct HandshakeMsg {
    pub app_name: [u8; 32],
    pub version: u32,
    pub hostname: [u8; 64],
    pub screen_width: u32,
    pub screen_height: u32,
    pub fps_cap: u32,
    pub supported_codecs: u8,
    pub monitor_count: u8,
    pub _reserved: [u8; 14],
}

impl HandshakeMsg {
    pub fn new(screen_w: u32, screen_h: u32) -> Self {
        let mut hs = Self {
            app_name: [0u8; 32],
            version: PROTOCOL_VERSION,
            hostname: [0u8; 64],
            screen_width: screen_w,
            screen_height: screen_h,
            fps_cap: 60,
            supported_codecs: 0x02,
            monitor_count: 1,
            _reserved: [0u8; 14],
        };
        let name = b"GamingEnjoy\0";
        hs.app_name[..name.len()].copy_from_slice(name);
        let hostname = get_hostname();
        let bytes = hostname.as_bytes();
        let len = bytes.len().min(63);
        hs.hostname[..len].copy_from_slice(&bytes[..len]);
        hs
    }

    pub fn app_name_str(&self) -> &str {
        let end = self.app_name.iter().position(|&b| b == 0).unwrap_or(32);
        std::str::from_utf8(&self.app_name[..end]).unwrap_or("")
    }

    pub fn hostname_str(&self) -> &str {
        let end = self.hostname.iter().position(|&b| b == 0).unwrap_or(64);
        std::str::from_utf8(&self.hostname[..end]).unwrap_or("")
    }
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct HandshakeAckMsg {
    pub accepted: bool,
    pub session_id: u32,
    pub granted_perms: u32,
    pub selected_codec: u8,
    pub encrypt: u8,
    pub _reserved: [u8; 2],
    pub reject_reason: [u8; 64],
}

impl HandshakeAckMsg {
    pub fn accept(session_id: u32, perms: PermFlag) -> Self {
        Self {
            accepted: true,
            session_id,
            granted_perms: perms.0,
            selected_codec: VideoCodec::H264 as u8,
            encrypt: 1,
            _reserved: [0u8; 2],
            reject_reason: [0u8; 64],
        }
    }
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct FrameStartMsg {
    pub frame_id: u32,
    pub width: u32,
    pub height: u32,
    pub total_size: u32,
    pub total_fragments: u32,
    pub pixel_format: u8,
    pub codec: u8,
    pub is_keyframe: u8,
    pub _reserved: u8,
    pub timestamp_us: u64,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct FrameDataMsg {
    pub frame_id: u32,
    pub fragment_idx: u16,
    pub total_fragments: u16,
    pub data_size: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct FrameAckMsg {
    pub frame_id: u32,
    pub rtt_us: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct InputMouseMsg {
    pub dx: i32,
    pub dy: i32,
    pub abs_x: i32,
    pub abs_y: i32,
    pub buttons: u32,
    pub wheel: i16,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct InputKeyMsg {
    pub vk_code: u16,
    pub key_down: bool,
    pub is_extended: bool,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct InputGamepadMsg {
    pub pad_id: u8,
    pub buttons: u16,
    pub left_thumb_x: i16,
    pub left_thumb_y: i16,
    pub right_thumb_x: i16,
    pub right_thumb_y: i16,
    pub left_trigger: u8,
    pub right_trigger: u8,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct KeepAliveMsg {
    pub timestamp_us: u64,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct DisconnectMsg {
    pub reason: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct AudioDataMsg {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples_count: u32,
    pub codec: u8,
    pub _reserved: [u8; 3],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct ClipboardMsg {
    pub data_type: u8,
    pub data_size: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct FileTransferRequestMsg {
    pub file_size: u64,
    pub file_name: [u8; 256],
    pub file_name_len: u16,
    pub _reserved: [u8; 6],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct FileTransferDataMsg {
    pub transfer_id: u32,
    pub offset: u64,
    pub data_size: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct FileTransferAckMsg {
    pub transfer_id: u32,
    pub bytes_received: u64,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MonitorInfoMsg {
    pub monitor_count: u8,
    pub _reserved: [u8; 7],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct MonitorSelectMsg {
    pub monitor_index: u8,
    pub _reserved: [u8; 7],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct CryptoKeyExchangeMsg {
    pub public_key: [u8; 32],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct CongestionReportMsg {
    pub rtt_us: u32,
    pub lost_frames: u32,
    pub bandwidth_kbps: u32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
pub struct QualityAdjustMsg {
    pub quality: u8,
    pub fps_cap: u8,
    pub bitrate_kbps: u32,
}

pub fn bytes_to_struct<T: Copy>(bytes: &[u8]) -> Option<T> {
    let size = std::mem::size_of::<T>();
    if bytes.len() < size { return None; }
    let mut buf = vec![0u8; size];
    buf.copy_from_slice(&bytes[..size]);
    Some(unsafe { std::ptr::read(buf.as_ptr() as *const T) })
}

pub fn struct_to_bytes<T: Copy>(s: &T) -> &[u8] {
    let size = std::mem::size_of::<T>();
    unsafe { std::slice::from_raw_parts(s as *const T as *const u8, size) }
}

fn get_hostname() -> String {
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "unknown".to_string())
}
