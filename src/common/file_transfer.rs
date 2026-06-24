use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use parking_lot::Mutex;
use std::time::{Duration, Instant};

const CHUNK_SIZE: usize = 32768;

#[derive(Clone, Debug)]
pub struct FileTransferRequest {
    pub transfer_id: u32,
    pub file_name: String,
    pub file_size: u64,
    pub incoming: bool,
}

#[derive(Clone, Debug)]
pub struct FileTransferProgress {
    pub transfer_id: u32,
    pub bytes_transferred: u64,
    pub total_bytes: u64,
    pub speed_bps: f64,
    pub status: TransferStatus,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TransferStatus {
    Pending,
    InProgress,
    Complete,
    Failed(String),
    Rejected,
}

struct ActiveTransfer {
    id: u32,
    file_name: String,
    file_size: u64,
    bytes_transferred: u64,
    file: Option<std::fs::File>,
    start_time: Instant,
    incoming: bool,
    status: TransferStatus,
}

pub struct FileTransferManager {
    transfers: Arc<Mutex<HashMap<u32, ActiveTransfer>>>,
    next_id: Arc<Mutex<u32>>,
    download_dir: PathBuf,
    auto_accept: Arc<Mutex<bool>>,
}

impl FileTransferManager {
    pub fn new() -> Self {
        let download_dir = dirs_next::download_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("GamingEnjoy");

        std::fs::create_dir_all(&download_dir).ok();

        Self {
            transfers: Arc::new(Mutex::new(HashMap::new())),
            next_id: Arc::new(Mutex::new(1)),
            download_dir,
            auto_accept: Arc::new(Mutex::new(false)),
        }
    }

    pub fn set_download_dir(&mut self, dir: PathBuf) {
        self.download_dir = dir;
        std::fs::create_dir_all(&self.download_dir).ok();
    }

    pub fn set_auto_accept(&self, auto: bool) {
        *self.auto_accept.lock() = auto;
    }

    pub fn prepare_send(&self, file_path: &str) -> Option<(u32, FileTransferRequest)> {
        let path = PathBuf::from(file_path);
        if !path.exists() { return None; }

        let metadata = path.metadata().ok()?;
        let file_name = path.file_name()?.to_string_lossy().to_string();
        let file_size = metadata.len();

        let mut id_lock = self.next_id.lock();
        let id = *id_lock;
        *id_lock += 1;

        let transfer = ActiveTransfer {
            id,
            file_name: file_name.clone(),
            file_size,
            bytes_transferred: 0,
            file: std::fs::File::open(&path).ok(),
            start_time: Instant::now(),
            incoming: false,
            status: TransferStatus::Pending,
        };

        self.transfers.lock().insert(id, transfer);

        let mut name_bytes = [0u8; 256];
        let name_data = file_name.as_bytes();
        let len = name_data.len().min(256);
        name_bytes[..len].copy_from_slice(&name_data[..len]);

        Some((id, FileTransferRequest {
            transfer_id: id,
            file_name,
            file_size,
            incoming: false,
        }))
    }

    pub fn accept_incoming(&self, request: &FileTransferRequest) -> bool {
        if *self.auto_accept.lock() || true {
            let file_path = self.download_dir.join(&request.file_name);
            match std::fs::File::create(&file_path) {
                Ok(file) => {
                    let mut id_lock = self.next_id.lock();
                    let id = *id_lock;
                    *id_lock += 1;

                    let transfer = ActiveTransfer {
                        id,
                        file_name: request.file_name.clone(),
                        file_size: request.file_size,
                        bytes_transferred: 0,
                        file: Some(file),
                        start_time: Instant::now(),
                        incoming: true,
                        status: TransferStatus::InProgress,
                    };
                    self.transfers.lock().insert(id, transfer);
                    true
                }
                Err(_) => false,
            }
        } else {
            false
        }
    }

    pub fn get_next_chunk(&self, transfer_id: u32) -> Option<Vec<u8>> {
        use std::io::Read;
        let mut transfers = self.transfers.lock();
        let transfer = transfers.get_mut(&transfer_id)?;

        if transfer.status != TransferStatus::Pending && transfer.status != TransferStatus::InProgress {
            return None;
        }

        let file = transfer.file.as_mut()?;
        let mut buf = vec![0u8; CHUNK_SIZE];
        match file.read(&mut buf) {
            Ok(0) => {
                transfer.status = TransferStatus::Complete;
                None
            }
            Ok(n) => {
                transfer.bytes_transferred += n as u64;
                transfer.status = TransferStatus::InProgress;
                buf.truncate(n);
                Some(buf)
            }
            Err(_) => {
                transfer.status = TransferStatus::Failed("Read error".into());
                None
            }
        }
    }

    pub fn receive_chunk(&self, transfer_id: u32, data: &[u8]) -> bool {
        use std::io::Write;
        let mut transfers = self.transfers.lock();
        let transfer = match transfers.get_mut(&transfer_id) {
            Some(t) => t,
            None => return false,
        };

        if let Some(ref mut file) = transfer.file {
            match file.write_all(data) {
                Ok(()) => {
                    transfer.bytes_transferred += data.len() as u64;
                    if transfer.bytes_transferred >= transfer.file_size {
                        transfer.status = TransferStatus::Complete;
                    }
                    true
                }
                Err(_) => {
                    transfer.status = TransferStatus::Failed("Write error".into());
                    false
                }
            }
        } else {
            false
        }
    }

    pub fn get_progress(&self) -> Vec<FileTransferProgress> {
        let transfers = self.transfers.lock();
        transfers.values().map(|t| {
            let elapsed = t.start_time.elapsed().as_secs_f64();
            let speed = if elapsed > 0.0 { t.bytes_transferred as f64 / elapsed } else { 0.0 };
            FileTransferProgress {
                transfer_id: t.id,
                bytes_transferred: t.bytes_transferred,
                total_bytes: t.file_size,
                speed_bps: speed,
                status: t.status.clone(),
            }
        }).collect()
    }

    pub fn is_complete(&self, transfer_id: u32) -> bool {
        let transfers = self.transfers.lock();
        transfers.get(&transfer_id).map_or(false, |t| t.status == TransferStatus::Complete)
    }

    pub fn cleanup_completed(&self) {
        let mut transfers = self.transfers.lock();
        transfers.retain(|_, t| t.status != TransferStatus::Complete);
    }
}

impl Clone for FileTransferManager {
    fn clone(&self) -> Self {
        Self {
            transfers: self.transfers.clone(),
            next_id: self.next_id.clone(),
            download_dir: self.download_dir.clone(),
            auto_accept: self.auto_accept.clone(),
        }
    }
}
