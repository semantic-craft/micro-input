use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use mi_model::private_fs::open_verified_readonly_file;
use mi_session::firmware_flash::{self, FirmwareFlashEvent, FirmwareFlashRequest};

const MAX_FLASH_REQUEST_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirmwareHelperCommand {
    Scan,
    Flash { request_json: Option<PathBuf> },
}

fn emit_jsonl_event(out: &mut impl Write, event: &FirmwareFlashEvent) -> bool {
    serde_json::to_writer(&mut *out, event).is_ok() && writeln!(out).is_ok() && out.flush().is_ok()
}

fn read_request_bytes(request_json: Option<&Path>) -> Result<Vec<u8>, String> {
    let mut raw = Vec::new();
    match request_json {
        Some(path) if path != Path::new("-") => {
            let file = open_verified_readonly_file(path)
                .map_err(|e| format!("无法读取固件刷写请求文件：{e}"))?;
            let meta = file
                .metadata()
                .map_err(|e| format!("无法检查固件刷写请求文件元数据：{e}"))?;
            if meta.len() > MAX_FLASH_REQUEST_BYTES {
                return Err(format!(
                    "固件刷写请求超出安全上限（{MAX_FLASH_REQUEST_BYTES} 字节）"
                ));
            }
            file.take(MAX_FLASH_REQUEST_BYTES.saturating_add(1))
                .read_to_end(&mut raw)
                .map_err(|e| format!("读取固件刷写请求文件失败：{e}"))?;
        }
        _ => {
            io::stdin()
                .take(MAX_FLASH_REQUEST_BYTES.saturating_add(1))
                .read_to_end(&mut raw)
                .map_err(|e| format!("读取标准输入固件刷写请求失败：{e}"))?;
        }
    }
    if raw.is_empty() {
        return Err("固件刷写请求为空".into());
    }
    if (raw.len() as u64) > MAX_FLASH_REQUEST_BYTES {
        return Err(format!(
            "固件刷写请求超出安全上限（{MAX_FLASH_REQUEST_BYTES} 字节）"
        ));
    }
    Ok(raw)
}

pub fn run(command: &FirmwareHelperCommand) -> i32 {
    match command {
        FirmwareHelperCommand::Scan => run_scan(),
        FirmwareHelperCommand::Flash { request_json } => run_flash(request_json.as_deref()),
    }
}

fn run_scan() -> i32 {
    match firmware_flash::enumerate_bootloaders() {
        Ok(ports) => {
            let stdout = io::stdout();
            let mut out = stdout.lock();
            if serde_json::to_writer(&mut out, &ports).is_err()
                || writeln!(out).is_err()
                || out.flush().is_err()
            {
                return 6;
            }
            0
        }
        Err(err) => {
            let _ = writeln!(io::stderr(), "{err}");
            6
        }
    }
}

fn run_flash(request_json: Option<&Path>) -> i32 {
    let stdout = io::stdout();
    let mut out = stdout.lock();

    let raw = match read_request_bytes(request_json) {
        Ok(raw) => raw,
        Err(message) => {
            let _ = emit_jsonl_event(
                &mut out,
                &FirmwareFlashEvent::Error {
                    message: message.clone(),
                },
            );
            let _ = writeln!(io::stderr(), "{message}");
            return 2;
        }
    };

    let request: FirmwareFlashRequest = match serde_json::from_slice(&raw) {
        Ok(req) => req,
        Err(err) => {
            let message = format!("固件刷写请求 JSON 无效：{err}");
            let _ = emit_jsonl_event(
                &mut out,
                &FirmwareFlashEvent::Error {
                    message: message.clone(),
                },
            );
            let _ = writeln!(io::stderr(), "{message}");
            return 2;
        }
    };

    let authorization = match request.validate_authorization() {
        Ok(auth) => auth,
        Err(message) => {
            let _ = emit_jsonl_event(
                &mut out,
                &FirmwareFlashEvent::Error {
                    message: message.clone(),
                },
            );
            let _ = writeln!(io::stderr(), "{message}");
            return 2;
        }
    };

    let result = firmware_flash::flash(
        &authorization,
        &request.firmware,
        &request.backup_root,
        |progress| {
            let _ = emit_jsonl_event(&mut out, &FirmwareFlashEvent::Progress(progress));
        },
    );

    match result {
        Ok(receipt) => {
            if !emit_jsonl_event(&mut out, &FirmwareFlashEvent::Receipt(receipt)) {
                return 6;
            }
            0
        }
        Err(message) => {
            let _ = emit_jsonl_event(
                &mut out,
                &FirmwareFlashEvent::Error {
                    message: message.clone(),
                },
            );
            let _ = writeln!(io::stderr(), "{message}");
            6
        }
    }
}
