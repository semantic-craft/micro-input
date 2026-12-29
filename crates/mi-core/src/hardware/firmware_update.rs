use crate::firmware_catalog::{self, DownloadedFirmware, FirmwareChannel, FirmwareRelease};
use mi_session::firmware_flash::{
    self, BootloaderPort, FirmwareFlashEvent, FirmwareFlashRequest, FlashProgress, FlashReceipt,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

const HELPER_SCAN_TIMEOUT: Duration = Duration::from_secs(10);
const HELPER_POST_EOF_GRACE: Duration = Duration::from_secs(5);
const MAX_HELPER_SCAN_STDOUT_BYTES: u64 = 256 * 1024;
const MAX_HELPER_FLASH_LINE_BYTES: usize = 64 * 1024;
const MAX_HELPER_STDERR_BYTES: u64 = 16 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FirmwareAction {
    Check { channel: FirmwareChannel },
    Download,
    PrepareDevice,
    ScanPorts,
    SelectPort { path: String },
    Install,
    Finish,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FirmwareProjection {
    pub channel: FirmwareChannel,
    pub current_version: Option<String>,
    pub version_status: String,
    pub release: Option<FirmwareRelease>,
    pub phase: String,
    pub message: String,
    pub busy: bool,
    pub downloaded: bool,
    pub digest_verified: bool,
    pub device_reserved: bool,
    pub ports: Vec<BootloaderPort>,
    pub selected_port: Option<String>,
    pub progress: Option<f64>,
    pub backup_path: Option<String>,
}
impl Default for FirmwareProjection {
    fn default() -> Self {
        Self {
            channel: FirmwareChannel::Stable,
            current_version: None,
            version_status: "当前运行版本尚未读取".into(),
            release: None,
            phase: "idle".into(),
            message: "检查 Creator Micro 2 官方稳定版固件".into(),
            busy: false,
            downloaded: false,
            digest_verified: false,
            device_reserved: false,
            ports: vec![],
            selected_port: None,
            progress: None,
            backup_path: None,
        }
    }
}

pub(crate) enum UpdateEvent {
    Release(Result<FirmwareRelease, String>),
    Download(Result<DownloadedFirmware, String>),
    Ports(Result<Vec<BootloaderPort>, String>),
    Bootloader(Result<Vec<BootloaderPort>, String>),
    Progress(firmware_flash::FlashProgress),
    Flashed(Result<firmware_flash::FlashReceipt, String>),
}

struct ChildCancellationState {
    cancelled: bool,
    child: Option<Child>,
}

pub(crate) struct ChildCancellation {
    state: Mutex<ChildCancellationState>,
}

impl ChildCancellation {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(ChildCancellationState {
                cancelled: false,
                child: None,
            }),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .cancelled
    }

    fn register_child(&self, mut child: Child) -> Result<(), String> {
        let previous = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if guard.cancelled {
                drop(guard);
                let _ = child.kill();
                let _ = child.wait();
                return Err("固件操作已取消".into());
            }
            guard.child.replace(child)
        };
        if let Some(mut old) = previous {
            let _ = old.kill();
            let _ = old.wait();
        }
        Ok(())
    }

    fn take_child(&self) -> Option<Child> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .child
            .take()
    }

    fn kill_active_child(&self) {
        if let Some(mut child) = self.take_child() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    pub fn cancel(&self) {
        let child = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.cancelled = true;
            guard.child.take()
        };
        if let Some(mut child) = child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

struct ActiveJobHandle(Arc<ChildCancellation>);

impl Drop for ActiveJobHandle {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

struct ReapOnDrop<'a>(&'a ChildCancellation);

impl Drop for ReapOnDrop<'_> {
    fn drop(&mut self) {
        self.0.kill_active_child();
    }
}

fn is_executable_file(path: &Path, reject_symlink: bool) -> bool {
    let meta = if reject_symlink {
        match fs::symlink_metadata(path) {
            Ok(meta) if !meta.file_type().is_symlink() => meta,
            _ => return false,
        }
    } else {
        match fs::metadata(path) {
            Ok(meta) => meta,
            Err(_) => return false,
        }
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        (meta.permissions().mode() & 0o111) != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn resolve_mi_helper_binary_from(
    current_exe: Option<&Path>,
    env_override: Option<&str>,
) -> Result<PathBuf, String> {
    if let Some(exe) = current_exe {
        if let Some(contents_dir) = exe.parent().and_then(Path::parent) {
            let bundled = contents_dir.join("Helpers").join("mi");
            if is_executable_file(&bundled, true) {
                return Ok(bundled);
            }
        }
    }
    if let Some(raw) = env_override {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            if is_executable_file(&path, false) {
                return Ok(path);
            }
            return Err(format!(
                "MI_CLI_BIN 指向的固件辅助程序不可执行：{}",
                path.display()
            ));
        }
    }
    Err("未找到内置固件辅助程序 Contents/Helpers/mi（开发或测试环境可设置 MI_CLI_BIN）".into())
}

pub(crate) fn resolve_mi_helper_binary() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().ok();
    let env_override = std::env::var("MI_CLI_BIN").ok();
    resolve_mi_helper_binary_from(exe.as_deref(), env_override.as_deref())
}

fn spawn_stderr_collector(
    stderr: Option<std::process::ChildStderr>,
) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stderr {
            let _ = (&mut pipe)
                .take(MAX_HELPER_STDERR_BYTES)
                .read_to_end(&mut buf);
            let _ = io::copy(&mut pipe, &mut io::sink());
        }
        buf
    })
}

fn wait_or_kill_child(
    mut child: Child,
    cancel: &ChildCancellation,
    grace: Duration,
) -> Result<ExitStatus, String> {
    let deadline = Instant::now() + grace;
    loop {
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("固件操作已取消".into());
        }
        match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("固件辅助程序关闭超时，已终止".into());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("等待固件辅助程序退出失败：{err}"));
            }
        }
    }
}

fn read_bounded_line<R: BufRead>(
    reader: &mut R,
    max_bytes: usize,
    buf: &mut Vec<u8>,
) -> Result<Option<String>, String> {
    buf.clear();
    let mut total = 0usize;
    loop {
        let available = reader
            .fill_buf()
            .map_err(|e| format!("读取固件辅助程序输出失败：{e}"))?;
        if available.is_empty() {
            if buf.is_empty() {
                return Ok(None);
            }
            break;
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            let take = pos + 1;
            if total.saturating_add(take) > max_bytes {
                return Err(format!(
                    "固件辅助程序单行输出超出安全上限（{max_bytes} 字节）"
                ));
            }
            buf.extend_from_slice(&available[..take]);
            reader.consume(take);
            break;
        }
        let len = available.len();
        if total.saturating_add(len) > max_bytes {
            return Err(format!(
                "固件辅助程序单行输出超出安全上限（{max_bytes} 字节）"
            ));
        }
        buf.extend_from_slice(available);
        total += len;
        reader.consume(len);
    }
    let line = String::from_utf8(buf.clone())
        .map_err(|e| format!("固件辅助程序输出包含无效 UTF-8：{e}"))?;
    Ok(Some(line))
}

pub(crate) fn enumerate_bootloaders_via_helper(
    cancel: Option<&ChildCancellation>,
) -> Result<Vec<BootloaderPort>, String> {
    let helper = resolve_mi_helper_binary()?;
    enumerate_bootloaders_with_helper(&helper, cancel, HELPER_SCAN_TIMEOUT)
}

fn enumerate_bootloaders_with_helper(
    helper: &Path,
    cancel: Option<&ChildCancellation>,
    timeout: Duration,
) -> Result<Vec<BootloaderPort>, String> {
    let local_cancel;
    let cancel = match cancel {
        Some(c) => c,
        None => {
            local_cancel = ChildCancellation::new();
            &local_cancel
        }
    };
    if cancel.is_cancelled() {
        return Err("固件操作已取消".into());
    }

    let mut child = Command::new(helper)
        .args(["_firmware", "scan"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("无法启动固件辅助程序（{}）：{e}", helper.display()))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取固件辅助程序输出".to_string())?;
    let stderr = child.stderr.take();
    cancel.register_child(child)?;
    let _reap_guard = ReapOnDrop(cancel);

    let stderr_thread = spawn_stderr_collector(stderr);
    let (out_tx, out_rx) = mpsc::sync_channel::<Result<Vec<u8>, String>>(1);
    let stdout_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let res = stdout
            .take(MAX_HELPER_SCAN_STDOUT_BYTES.saturating_add(1))
            .read_to_end(&mut buf)
            .map(|_| buf)
            .map_err(|e| format!("读取串口扫描结果失败：{e}"));
        let _ = out_tx.send(res);
    });

    let read_result = match out_rx.recv_timeout(timeout) {
        Ok(res) => res,
        Err(mpsc::RecvTimeoutError::Timeout) => {
            cancel.kill_active_child();
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            if cancel.is_cancelled() {
                return Err("固件操作已取消".into());
            }
            return Err("查找引导模式串口超时".into());
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            cancel.kill_active_child();
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err("串口扫描输出读取异常中断".into());
        }
    };

    if let Ok(ref bytes) = read_result {
        if (bytes.len() as u64) > MAX_HELPER_SCAN_STDOUT_BYTES {
            cancel.kill_active_child();
            let _ = stdout_thread.join();
            let _ = stderr_thread.join();
            return Err(format!(
                "串口扫描响应超出安全上限（{MAX_HELPER_SCAN_STDOUT_BYTES} 字节）"
            ));
        }
    }

    let status = match cancel.take_child() {
        Some(child) => match wait_or_kill_child(child, cancel, HELPER_POST_EOF_GRACE) {
            Ok(status) => Some(status),
            Err(err) => {
                let _ = stdout_thread.join();
                let _ = stderr_thread.join();
                return Err(err);
            }
        },
        None => None,
    };
    let _ = stdout_thread.join();
    let stderr_bytes = stderr_thread.join().unwrap_or_default();

    if cancel.is_cancelled() {
        return Err("固件操作已取消".into());
    }
    let bytes = read_result?;
    let Some(status) = status else {
        return Err("固件辅助程序异常终止".into());
    };
    if !status.success() {
        let stderr_text = String::from_utf8_lossy(&stderr_bytes);
        let detail = stderr_text.trim();
        if detail.is_empty() {
            return Err(format!(
                "查找引导模式串口失败（退出码 {:?}）",
                status.code()
            ));
        }
        return Err(detail.to_string());
    }
    serde_json::from_slice::<Vec<BootloaderPort>>(&bytes)
        .map_err(|e| format!("引导模式串口列表解析失败：{e}"))
}

fn flash_with_helper(
    helper: &Path,
    request: &FirmwareFlashRequest,
    cancel: Option<&ChildCancellation>,
    mut on_progress: impl FnMut(FlashProgress) -> bool,
) -> Result<FlashReceipt, String> {
    let local_cancel;
    let cancel = match cancel {
        Some(c) => c,
        None => {
            local_cancel = ChildCancellation::new();
            &local_cancel
        }
    };
    if cancel.is_cancelled() {
        return Err("固件操作已取消；设备状态尚未确认".into());
    }

    let request_bytes =
        serde_json::to_vec(request).map_err(|e| format!("无法编码固件刷写请求：{e}"))?;

    let mut child = Command::new(helper)
        .args(["_firmware", "flash"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("无法启动固件辅助程序（{}）：{e}", helper.display()))?;

    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "无法向固件辅助程序发送刷写请求".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取固件辅助程序输出".to_string())?;
    let stderr = child.stderr.take();
    cancel.register_child(child)?;
    let _reap_guard = ReapOnDrop(cancel);

    let stderr_thread = spawn_stderr_collector(stderr);
    let stdin_write_error = match stdin.write_all(&request_bytes).and_then(|_| stdin.flush()) {
        Ok(()) => None,
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => None,
        Err(err) => Some(format!("向固件辅助程序发送刷写请求失败：{err}")),
    };
    drop(stdin);

    let mut reader = BufReader::new(stdout);
    let mut line_buf = Vec::new();
    let mut final_receipt: Option<FlashReceipt> = None;
    let mut final_error: Option<String> = None;
    let mut stream_error: Option<String> = None;

    loop {
        if cancel.is_cancelled() {
            stream_error = Some("固件操作已取消；设备状态尚未确认".into());
            break;
        }
        match read_bounded_line(&mut reader, MAX_HELPER_FLASH_LINE_BYTES, &mut line_buf) {
            Ok(None) => break,
            Ok(Some(line)) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let event: FirmwareFlashEvent = match serde_json::from_str(trimmed) {
                    Ok(ev) => ev,
                    Err(err) => {
                        stream_error = Some(format!(
                            "固件辅助程序输出格式无效（{err}）；设备状态尚未确认"
                        ));
                        break;
                    }
                };
                match event {
                    FirmwareFlashEvent::Progress(progress) => {
                        if final_receipt.is_some() || final_error.is_some() {
                            stream_error =
                                Some("固件辅助程序输出顺序异常；设备状态尚未确认".into());
                            break;
                        }
                        if !on_progress(progress) {
                            stream_error = Some("固件进度接收通道已关闭；设备状态尚未确认".into());
                            break;
                        }
                    }
                    FirmwareFlashEvent::Receipt(receipt) => {
                        if final_receipt.is_some() || final_error.is_some() {
                            stream_error =
                                Some("固件辅助程序返回了重复的终态事件；设备状态尚未确认".into());
                            break;
                        }
                        final_receipt = Some(receipt);
                    }
                    FirmwareFlashEvent::Error { message } => {
                        if final_receipt.is_some() || final_error.is_some() {
                            stream_error =
                                Some("固件辅助程序返回了冲突的终态事件；设备状态尚未确认".into());
                            break;
                        }
                        final_error = Some(message);
                    }
                }
            }
            Err(err) => {
                stream_error = Some(err);
                break;
            }
        }
    }

    if let Some(err) = stream_error {
        cancel.kill_active_child();
        let _ = stderr_thread.join();
        if cancel.is_cancelled() {
            return Err("固件操作已取消；设备状态尚未确认".into());
        }
        return Err(err);
    }

    let status = match cancel.take_child() {
        Some(child) => match wait_or_kill_child(child, cancel, HELPER_POST_EOF_GRACE) {
            Ok(status) => Some(status),
            Err(err) => {
                let _ = stderr_thread.join();
                return Err(err);
            }
        },
        None => None,
    };
    let stderr_bytes = stderr_thread.join().unwrap_or_default();

    if cancel.is_cancelled() {
        return Err("固件操作已取消；设备状态尚未确认".into());
    }
    if let Some(message) = final_error {
        return Err(message);
    }
    if let Some(receipt) = final_receipt {
        if status.is_some_and(|s| s.success()) {
            return Ok(receipt);
        }
        return Err(format!(
            "固件辅助程序返回收据后异常退出（退出码 {:?}）；设备状态尚未确认",
            status.and_then(|s| s.code())
        ));
    }
    if let Some(err) = stdin_write_error {
        return Err(err);
    }
    let stderr_text = String::from_utf8_lossy(&stderr_bytes);
    let detail = stderr_text.trim();
    if !detail.is_empty() {
        return Err(detail.to_string());
    }
    Err(format!(
        "固件辅助程序未返回刷写结果（退出码 {:?}）；设备状态尚未确认",
        status.and_then(|s| s.code())
    ))
}

#[derive(Default)]
pub(crate) struct FirmwareUpdater {
    projection: FirmwareProjection,
    resume_auto_connect: Option<bool>,
    expected_serial: Option<String>,
    downloaded: Option<DownloadedFirmware>,
    events: Option<mpsc::Receiver<UpdateEvent>>,
    active_job: Option<ActiveJobHandle>,
}

fn ensure_private_downloads_dir(root: &Path) -> Result<std::path::PathBuf, String> {
    let directory = root.join("firmware-downloads");
    mi_macos::ensure_private_dir(&directory)?;
    Ok(directory)
}
impl FirmwareUpdater {
    pub(crate) fn project(&self, include_details: bool) -> FirmwareProjection {
        if include_details {
            self.projection.clone()
        } else {
            FirmwareProjection {
                busy: self.projection.busy,
                device_reserved: self.reserved(),
                ..Default::default()
            }
        }
    }
    pub(crate) fn is_busy(&self) -> bool {
        self.projection.busy
    }
    pub(crate) fn display_text(&self) -> (&str, &str) {
        (&self.projection.phase, &self.projection.message)
    }
    pub(crate) fn report_error(&mut self, message: &str) {
        self.projection.message = message.to_owned();
    }
    pub(crate) fn discovery_failed(&mut self, message: &str) {
        self.projection.phase = "failed".into();
        self.report_error(message);
    }
    pub(crate) fn require_verified_download(&self) -> Result<(), String> {
        if !self.projection.downloaded {
            return Err("请先下载并校验固件".into());
        }
        if !self.projection.digest_verified {
            return Err("官方未提供可核验摘要，不能启动自动安装".into());
        }
        Ok(())
    }
    pub(crate) fn reserve_device(&mut self, auto_connect: bool) {
        self.projection.device_reserved = true;
        self.resume_auto_connect.get_or_insert(auto_connect);
    }
    pub(crate) fn restore_auto_connect(&mut self, auto_connect: &mut bool) {
        if let Some(previous) = self.resume_auto_connect.take() {
            *auto_connect = previous;
        }
    }
    pub(crate) fn clear_target(&mut self) {
        self.cancel_active_job();
        self.expected_serial = None;
    }
    pub(crate) fn offer_bootloader_ports(&mut self, ports: Vec<BootloaderPort>) {
        self.projection.ports = ports;
        self.projection.selected_port = None;
        self.projection.phase = "select_port".into();
        self.projection.message = "检测到设备已处于引导模式，请核对并选择对应串口".into();
    }
    pub(crate) fn expect_usb_target(
        &mut self,
        target: &mi_transport::HidCandidate,
    ) -> Option<String> {
        let expected_serial = target
            .serial_number
            .as_deref()
            .and_then(firmware_flash::normalize_serial_identifier);
        self.expected_serial = expected_serial.clone();
        expected_serial
    }
    pub(crate) fn select_port(&mut self, path: String) -> Result<(), String> {
        if !self.reserved() || !self.projection.ports.iter().any(|p| p.path == path) {
            return Err("串口不在本次发现结果中，请重新查找".into());
        }
        self.projection.selected_port = Some(path);
        Ok(())
    }
    pub(crate) fn finish(&mut self) -> Result<(), String> {
        if !self.reserved() {
            return Err("当前没有设备更新流程".into());
        }
        self.clear_target();
        self.projection.device_reserved = false;
        self.projection.phase = "idle".into();
        self.projection.ports.clear();
        self.projection.selected_port = None;
        self.projection.message =
            "固件流程已结束。请重新连接设备核对运行版本与键位；新固件的配置兼容性需另行核验。"
                .into();
        Ok(())
    }

    #[cfg(test)]
    pub(crate) fn test_projection(&mut self) -> &mut FirmwareProjection {
        &mut self.projection
    }
    #[cfg(test)]
    pub(crate) fn expected_serial_for_test(&self) -> Option<&str> {
        self.expected_serial.as_deref()
    }

    pub fn reserved(&self) -> bool {
        self.projection.device_reserved
    }
    pub fn is_active(&self) -> bool {
        self.projection.busy || self.events.is_some()
    }
    pub fn start(&mut self, phase: &str, message: &str) -> mpsc::Sender<UpdateEvent> {
        self.start_cancellable(phase, message).0
    }
    pub fn start_cancellable(
        &mut self,
        phase: &str,
        message: &str,
    ) -> (mpsc::Sender<UpdateEvent>, Arc<ChildCancellation>) {
        self.active_job = None;
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(ChildCancellation::new());
        self.events = Some(rx);
        self.active_job = Some(ActiveJobHandle(Arc::clone(&cancel)));
        self.projection.busy = true;
        self.projection.phase = phase.into();
        self.projection.message = message.into();
        self.projection.progress = None;
        (tx, cancel)
    }
    pub fn cancel_active_job(&mut self) {
        self.active_job = None;
    }
    pub fn check(&mut self, channel: FirmwareChannel) {
        self.projection.channel = channel;
        self.projection.release = None;
        self.projection.downloaded = false;
        self.projection.digest_verified = false;
        self.downloaded = None;
        let tx = self.start("checking", "正在读取官方固件发布…");
        std::thread::spawn(move || {
            let _ = tx.send(UpdateEvent::Release(firmware_catalog::fetch_release(
                channel,
            )));
        });
    }
    pub fn download(&mut self, root: &Path) -> Result<(), String> {
        let release = self.projection.release.clone().ok_or("请先检查固件更新")?;
        let directory = ensure_private_downloads_dir(root)?;
        let destination = directory.join(format!(
            "{}-{}.bin",
            release.version,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos()
        ));
        let tx = self.start("downloading", "正在下载并校验官方固件…");
        std::thread::spawn(move || {
            let _ = tx.send(UpdateEvent::Download(firmware_catalog::download_release(
                &release,
                &destination,
            )));
        });
        Ok(())
    }
    pub fn scan(&mut self) {
        self.projection.selected_port = None;
        self.projection.ports.clear();
        let expected_serial = self.expected_serial.clone();
        let (tx, cancel) = self.start_cancellable("scanning", "正在查找引导模式设备…");
        std::thread::spawn(move || {
            let ports = enumerate_bootloaders_via_helper(Some(&cancel)).map(|ports| {
                firmware_flash::filter_ports_for_expected_serial(ports, expected_serial.as_deref())
            });
            let _ = tx.send(UpdateEvent::Ports(ports));
        });
    }
    #[cfg(test)]
    fn scan_with_helper(&mut self, helper: PathBuf) {
        self.projection.selected_port = None;
        self.projection.ports.clear();
        let expected_serial = self.expected_serial.clone();
        let (tx, cancel) = self.start_cancellable("scanning", "正在查找引导模式设备…");
        std::thread::spawn(move || {
            let ports = enumerate_bootloaders_with_helper(
                &helper,
                Some(&cancel),
                HELPER_SCAN_TIMEOUT,
            )
            .map(|ports| {
                firmware_flash::filter_ports_for_expected_serial(ports, expected_serial.as_deref())
            });
            let _ = tx.send(UpdateEvent::Ports(ports));
        });
    }
    fn prepare_flash_request(&self, root: &Path) -> Result<FirmwareFlashRequest, String> {
        if !self.reserved() {
            return Err("请先暂停设备控制并准备更新".into());
        }
        let firmware = self.downloaded.clone().ok_or("尚未下载固件")?;
        if !firmware.digest_verified {
            return Err("官方未提供可核验摘要，不能自动安装".into());
        }
        let port = self
            .projection
            .ports
            .iter()
            .find(|p| Some(&p.path) == self.projection.selected_port.as_ref())
            .cloned()
            .ok_or("请选择这把 Creator Micro 2 对应的引导模式串口")?;
        if !port.matches_expected_serial(self.expected_serial.as_deref()) {
            return Err("所选串口序列号与已准备设备不匹配，请重新选择".into());
        }
        let authorization =
            firmware_flash::ConfirmedFlashAuthorization::new(port, true, self.reserved())?;
        let backup_root = root.join("firmware-backups");
        Ok(FirmwareFlashRequest::from_authorization(
            &authorization,
            firmware,
            backup_root,
        ))
    }
    pub fn install(&mut self, root: &Path) -> Result<(), String> {
        let request = self.prepare_flash_request(root)?;
        let helper = resolve_mi_helper_binary()?;
        self.start_flash_with_helper(helper, request);
        Ok(())
    }
    #[cfg(test)]
    fn install_with_helper(&mut self, root: &Path, helper: PathBuf) -> Result<(), String> {
        let request = self.prepare_flash_request(root)?;
        self.start_flash_with_helper(helper, request);
        Ok(())
    }
    fn start_flash_with_helper(&mut self, helper: PathBuf, request: FirmwareFlashRequest) {
        self.projection.backup_path = None;
        let (tx, cancel) =
            self.start_cancellable("connecting", "正在连接所选设备；完整备份后才会写入…");
        std::thread::spawn(move || {
            let result = flash_with_helper(&helper, &request, Some(&cancel), |progress| {
                tx.send(UpdateEvent::Progress(progress)).is_ok()
            });
            let _ = tx.send(UpdateEvent::Flashed(result));
        });
    }
    pub fn poll(&mut self) -> bool {
        let mut dirty = false;
        loop {
            let event = match self.events.as_ref().map(|rx| rx.try_recv()) {
                Some(Ok(event)) => event,
                Some(Err(mpsc::TryRecvError::Disconnected)) => {
                    self.events = None;
                    self.active_job = None;
                    if self.projection.busy {
                        self.fail("后台操作中断；设备状态尚未确认".into());
                        dirty = true;
                    }
                    break;
                }
                _ => break,
            };
            self.accept(event);
            dirty = true;
        }
        dirty
    }
    fn fail(&mut self, error: String) {
        self.active_job = None;
        self.projection.busy = false;
        self.projection.phase = "failed".into();
        self.projection.message = error;
        self.projection.progress = None;
    }
    fn accept(&mut self, event: UpdateEvent) {
        match event {
            UpdateEvent::Release(Ok(release)) => {
                self.active_job = None;
                self.projection.message = format!(
                    "官方{}：{}",
                    if release.prerelease {
                        "预发布版"
                    } else {
                        "稳定版"
                    },
                    release.tag
                );
                self.projection.release = Some(release);
                self.projection.phase = "available".into();
                self.projection.busy = false;
            }
            UpdateEvent::Download(Ok(download)) => {
                self.active_job = None;
                self.projection.downloaded = true;
                self.projection.digest_verified = download.digest_verified;
                self.projection.message = if download.digest_verified {
                    "下载完成，SHA-256 与官方附件摘要一致"
                } else {
                    "下载完成；官方未提供摘要，仅记录本地 SHA-256"
                }
                .into();
                self.downloaded = Some(download);
                self.projection.phase = "downloaded".into();
                self.projection.busy = false;
            }
            UpdateEvent::Ports(Ok(ports)) => {
                self.active_job = None;
                let ports = firmware_flash::filter_ports_for_expected_serial(
                    ports,
                    self.expected_serial.as_deref(),
                );
                self.projection.message = if ports.is_empty() {
                    "尚未发现引导模式串口，可稍后重新查找"
                } else {
                    "请明确选择这把 Creator Micro 2 的串口；Espressif 名称本身不能确认型号"
                }
                .into();
                self.projection.ports = ports;
                self.projection.phase = "select_port".into();
                self.projection.busy = false;
            }
            UpdateEvent::Bootloader(result) => {
                self.active_job = None;
                self.projection.busy = false;
                match result {
                    Ok(ports) => {
                        let ports = firmware_flash::filter_ports_for_expected_serial(
                            ports,
                            self.expected_serial.as_deref(),
                        );
                        self.projection.message = if ports.is_empty() {
                            "已请求进入引导模式，暂未自动发现串口，请点击「查找串口」确认".into()
                        } else {
                            "已进入引导模式并发现以下串口，请核对并手动选择设备串口".into()
                        };
                        self.projection.ports = ports;
                        self.projection.selected_port = None;
                        self.projection.phase = "select_port".into();
                    }
                    Err(error) => {
                        self.projection.phase = "bootloader_requested".into();
                        self.projection.message = format!(
                            "引导模式请求结果未确认：{error}。请查找串口确认设备状态；不会自动重发。"
                        );
                    }
                }
            }
            UpdateEvent::Progress(progress) => {
                if let Some(path) = progress.backup_dir {
                    self.projection.backup_path = Some(path.to_string_lossy().into_owned());
                }
                self.projection.phase = progress.phase.clone();
                self.projection.message = match progress.phase.as_str() {
                    "connecting" => "正在连接设备…",
                    "backing_up" => "正在保存完整 Flash 备份，请保持连接…",
                    "writing" => "正在写入固件，请勿断开设备或退出应用…",
                    "verifying" => "正在校验写入结果…",
                    "restarting" => "正在重启设备…",
                    _ => "正在更新固件…",
                }
                .into();
                self.projection.progress =
                    (progress.total > 0).then(|| progress.completed as f64 / progress.total as f64);
            }
            UpdateEvent::Flashed(Ok(receipt)) => {
                self.active_job = None;
                self.projection.backup_path =
                    Some(receipt.backup_dir.to_string_lossy().into_owned());
                self.projection.busy = false;
                self.projection.phase = "flash_verified".into();
                self.projection.message =
                    "固件写入校验通过；运行版本与原键位尚待重连核对。完整 Flash 备份已保留。"
                        .into();
                self.projection.selected_port = None;
                self.projection.ports.clear();
            }
            UpdateEvent::Release(Err(e))
            | UpdateEvent::Download(Err(e))
            | UpdateEvent::Ports(Err(e))
            | UpdateEvent::Flashed(Err(e)) => self.fail(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disconnect_during_worker_never_reports_success_or_releases_device() {
        let mut updater = FirmwareUpdater::default();
        updater.projection.device_reserved = true;
        drop(updater.start("writing", "写入中"));
        updater.poll();
        assert_eq!(updater.projection.phase, "failed");
        assert!(updater.reserved());
        assert!(!updater.projection.busy);
    }
    #[test]
    fn discovery_never_selects_a_port_and_install_requires_reservation() {
        let mut updater = FirmwareUpdater::default();
        updater.accept(UpdateEvent::Ports(Ok(vec![])));
        assert!(updater.projection.selected_port.is_none());
        assert!(updater.install(Path::new("unused")).is_err());
        assert_eq!(updater.projection.channel, FirmwareChannel::Stable);
    }

    #[test]
    fn bootloader_discovery_populates_ports_without_auto_selecting() {
        let mut updater = FirmwareUpdater::default();
        updater.projection.device_reserved = true;
        updater.projection.busy = true;
        updater.projection.selected_port = Some("/dev/cu.stale".into());
        let port = BootloaderPort {
            path: "/dev/cu.usbmodem-test-101".into(),
            vid: 0x303a,
            pid: 0x1001,
            serial_number: Some("ABC123".into()),
            manufacturer: Some("Espressif".into()),
            product: Some("USB JTAG".into()),
        };
        updater.accept(UpdateEvent::Bootloader(Ok(vec![port.clone()])));
        assert!(!updater.projection.busy);
        assert_eq!(updater.projection.phase, "select_port");
        assert!(updater.projection.selected_port.is_none());
        assert_eq!(updater.projection.ports, vec![port]);

        updater.accept(UpdateEvent::Bootloader(Err("timeout".into())));
        assert_eq!(updater.projection.phase, "bootloader_requested");
        assert!(updater.projection.message.contains("timeout"));
    }

    #[cfg(unix)]
    #[test]
    fn download_creates_firmware_downloads_dir_with_0700_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let existing_root = dir.path().join("existing");
        let existing_dl = existing_root.join("firmware-downloads");
        std::fs::create_dir_all(&existing_dl).unwrap();
        std::fs::set_permissions(&existing_dl, std::fs::Permissions::from_mode(0o755)).unwrap();

        let fresh_root = dir.path().join("fresh");
        std::fs::create_dir_all(&fresh_root).unwrap();

        for root in [&existing_root, &fresh_root] {
            let mut updater = FirmwareUpdater::default();
            updater.projection.release = Some(FirmwareRelease {
                version: "0.6.3".into(),
                tag: "v0.6.3".into(),
                prerelease: false,
                published_at: None,
                notes: String::new(),
                release_url: format!("{}/tag/v0.6.3", firmware_catalog::RELEASES_URL),
                asset: firmware_catalog::FirmwareAsset {
                    name: "firmware_0.6.3_merged.bin".into(),
                    url: "file:///nonexistent-firmware.bin".into(),
                    size: 3,
                    sha256: None,
                },
            });
            updater.download(root).unwrap();
            let mode = std::fs::metadata(root.join("firmware-downloads"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(
                mode,
                0o700,
                "firmware-downloads in {} must have 0o700 permissions",
                root.display()
            );
        }
    }

    #[test]
    fn updater_correlates_bootloader_and_scanned_ports_against_expected_hid_serial() {
        let mut updater = FirmwareUpdater::default();
        updater.projection.device_reserved = true;
        updater.expected_serial = Some("aa:bb:cc:11:22:33".into());
        let matching = BootloaderPort {
            path: "/dev/cu.usbmodem-test-1".into(),
            vid: 0x303a,
            pid: 0x1001,
            serial_number: Some("AABBCC112233".into()),
            manufacturer: Some("Espressif".into()),
            product: Some("USB JTAG".into()),
        };
        let other = BootloaderPort {
            path: "/dev/cu.usbmodem-test-2".into(),
            serial_number: Some("998877665544".into()),
            ..matching.clone()
        };
        updater.accept(UpdateEvent::Bootloader(Ok(vec![
            other.clone(),
            matching.clone(),
        ])));
        assert_eq!(updater.projection.ports, vec![matching.clone()]);

        updater.accept(UpdateEvent::Ports(Ok(vec![other])));
        assert!(updater.projection.ports.is_empty());

        updater.expected_serial = None;
        updater.accept(UpdateEvent::Ports(Ok(vec![matching.clone()])));
        assert_eq!(updater.projection.ports, vec![matching]);
    }

    #[cfg(unix)]
    fn write_exec_script(dir: &Path, name: &str, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        fs::write(&path, body).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    fn wait_until_not_busy(updater: &mut FirmwareUpdater, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        while updater.projection.busy && Instant::now() < deadline {
            updater.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        updater.poll();
    }

    #[cfg(unix)]
    #[test]
    fn resolve_mi_helper_prefers_bundled_contents_helpers_and_falls_back_to_env() {
        use std::os::unix::fs::{symlink, PermissionsExt};

        let dir = tempfile::tempdir().unwrap();
        let macos_dir = dir.path().join("App.app/Contents/MacOS");
        let helpers_dir = dir.path().join("App.app/Contents/Helpers");
        fs::create_dir_all(&macos_dir).unwrap();
        fs::create_dir_all(&helpers_dir).unwrap();
        let fake_exe = macos_dir.join("MicroInput");
        fs::write(&fake_exe, b"").unwrap();

        let env_bin = write_exec_script(dir.path(), "env-mi", "#!/bin/sh\nexit 0\n");

        // Without bundled helper, falls back to MI_CLI_BIN.
        assert_eq!(
            resolve_mi_helper_binary_from(Some(&fake_exe), env_bin.to_str()).unwrap(),
            env_bin
        );

        // Symlink inside Contents/Helpers/mi is rejected as bundled helper, falling back cleanly.
        let bundled = helpers_dir.join("mi");
        symlink(&env_bin, &bundled).unwrap();
        assert_eq!(
            resolve_mi_helper_binary_from(Some(&fake_exe), env_bin.to_str()).unwrap(),
            env_bin
        );
        assert!(resolve_mi_helper_binary_from(Some(&fake_exe), None).is_err());
        fs::remove_file(&bundled).unwrap();

        // Regular executable Contents/Helpers/mi takes precedence over MI_CLI_BIN.
        fs::write(&bundled, b"#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&bundled, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            resolve_mi_helper_binary_from(Some(&fake_exe), env_bin.to_str()).unwrap(),
            bundled
        );

        // Non-executable MI_CLI_BIN is rejected.
        let non_exec = dir.path().join("non-exec-mi");
        fs::write(&non_exec, b"#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&non_exec, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(resolve_mi_helper_binary_from(None, non_exec.to_str()).is_err());
        assert!(resolve_mi_helper_binary_from(None, None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn scan_via_helper_parses_ports_filters_serial_and_enforces_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let ok_script = write_exec_script(
            dir.path(),
            "helper-scan-ok",
            r#"#!/bin/sh
if [ "$1" != "_firmware" ] || [ "$2" != "scan" ]; then
  echo "bad args: $*" >&2
  exit 2
fi
printf '[{"path":"/dev/cu.usbmodem-test-1","vid":12346,"pid":4097,"serial_number":"AABBCC112233","manufacturer":"Espressif","product":"USB JTAG"},{"path":"/dev/cu.usbmodem-test-2","vid":12346,"pid":4097,"serial_number":"998877665544","manufacturer":"Espressif","product":"USB JTAG"}]\n'
"#,
        );
        let mut updater = FirmwareUpdater::default();
        updater.expected_serial = Some("aa:bb:cc:11:22:33".into());
        updater.scan_with_helper(ok_script);
        wait_until_not_busy(&mut updater, Duration::from_secs(3));
        assert!(!updater.projection.busy);
        assert_eq!(updater.projection.phase, "select_port");
        assert!(updater.projection.selected_port.is_none());
        assert_eq!(updater.projection.ports.len(), 1);
        assert_eq!(updater.projection.ports[0].path, "/dev/cu.usbmodem-test-1");

        let pid_file = dir.path().join("hang.pid");
        let hang_script = write_exec_script(
            dir.path(),
            "helper-scan-hang",
            &format!(
                "#!/bin/sh\necho $$ > {}\nexec sleep 60\n",
                pid_file.display()
            ),
        );
        let err = enumerate_bootloaders_with_helper(&hang_script, None, Duration::from_millis(150))
            .unwrap_err();
        assert!(err.contains("超时"), "unexpected timeout err: {err}");
        if let Ok(raw_pid) = fs::read_to_string(&pid_file) {
            if let Ok(pid) = raw_pid.trim().parse::<i32>() {
                assert!(
                    !mi_macos::is_process_alive(pid),
                    "timed-out scan helper pid {pid} must be killed and reaped"
                );
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn install_via_helper_streams_jsonl_progress_and_completes_with_receipt() {
        let dir = tempfile::tempdir().unwrap();
        let seen_req = dir.path().join("seen-request.json");
        let backup_dir = dir.path().join("backup-test-1");
        let helper = write_exec_script(
            dir.path(),
            "helper-flash-ok",
            &format!(
                r#"#!/bin/sh
if [ "$1" != "_firmware" ] || [ "$2" != "flash" ]; then
  echo "bad args" >&2
  exit 2
fi
cat > "{seen}"
printf '{{"event":"progress","phase":"connecting","completed":0,"total":0,"backup_dir":"{bdir}"}}\n'
printf '{{"event":"progress","phase":"backing_up","completed":0,"total":100,"backup_dir":null}}\n'
printf '{{"event":"progress","phase":"writing","completed":50,"total":100,"backup_dir":null}}\n'
printf '{{"event":"progress","phase":"verifying","completed":100,"total":100,"backup_dir":null}}\n'
printf '{{"event":"receipt","backup_dir":"{bdir}","backup_sha256":"aaa","firmware_sha256":"bbb","flash_size":16777216,"status":"flash_verified_runtime_unverified"}}\n'
"#,
                seen = seen_req.display(),
                bdir = backup_dir.display(),
            ),
        );

        let port = BootloaderPort {
            path: "/dev/cu.usbmodem-test-1".into(),
            vid: 0x303a,
            pid: 0x1001,
            serial_number: Some("AABBCC112233".into()),
            manufacturer: Some("Espressif".into()),
            product: Some("USB JTAG".into()),
        };
        let mut updater = FirmwareUpdater::default();
        updater.projection.device_reserved = true;
        updater.expected_serial = Some("aa:bb:cc:11:22:33".into());
        updater.projection.ports = vec![port.clone()];
        updater.projection.selected_port = Some(port.path.clone());
        updater.downloaded = Some(DownloadedFirmware {
            path: dir.path().join("fw.bin"),
            sha256: "bbb".into(),
            digest_verified: true,
            size: 24,
        });

        updater.install_with_helper(dir.path(), helper).unwrap();
        wait_until_not_busy(&mut updater, Duration::from_secs(3));
        assert!(!updater.projection.busy);
        assert_eq!(updater.projection.phase, "flash_verified");
        assert_eq!(
            updater.projection.backup_path.as_deref(),
            Some(backup_dir.to_string_lossy().as_ref())
        );
        assert!(updater.projection.selected_port.is_none());
        assert!(updater.projection.ports.is_empty());

        let decoded: FirmwareFlashRequest =
            serde_json::from_slice(&fs::read(&seen_req).unwrap()).unwrap();
        assert_eq!(decoded.schema_version, 1);
        assert!(decoded.model_and_port_confirmed);
        assert!(decoded.hid_sessions_suspended);
        assert_eq!(decoded.port, port);
        assert_eq!(decoded.backup_root, dir.path().join("firmware-backups"));
    }

    #[cfg(unix)]
    #[test]
    fn install_via_helper_fails_closed_on_error_event_nonzero_exit_and_malformed_jsonl() {
        let dir = tempfile::tempdir().unwrap();
        let port = BootloaderPort {
            path: "/dev/cu.usbmodem-test-1".into(),
            vid: 0x303a,
            pid: 0x1001,
            serial_number: Some("AABBCC112233".into()),
            manufacturer: Some("Espressif".into()),
            product: None,
        };
        let auth = firmware_flash::ConfirmedFlashAuthorization::new(port, true, true).unwrap();
        let req = FirmwareFlashRequest::from_authorization(
            &auth,
            DownloadedFirmware {
                path: dir.path().join("fw.bin"),
                sha256: "bbb".into(),
                digest_verified: true,
                size: 24,
            },
            dir.path().join("firmware-backups"),
        );

        let err_script = write_exec_script(
            dir.path(),
            "helper-flash-err",
            "#!/bin/sh\ncat >/dev/null\nprintf '{\"event\":\"error\",\"message\":\"分区表布局不同\"}\\n'\nexit 6\n",
        );
        let err = flash_with_helper(&err_script, &req, None, |_| true).unwrap_err();
        assert!(err.contains("分区表布局不同"), "unexpected err: {err}");

        let nonzero_after_receipt = write_exec_script(
            dir.path(),
            "helper-flash-nonzero",
            "#!/bin/sh\ncat >/dev/null\nprintf '{\"event\":\"receipt\",\"backup_dir\":\"/tmp/b\",\"backup_sha256\":\"a\",\"firmware_sha256\":\"b\",\"flash_size\":16,\"status\":\"ok\"}\\n'\nexit 6\n",
        );
        let err = flash_with_helper(&nonzero_after_receipt, &req, None, |_| true).unwrap_err();
        assert!(err.contains("异常退出"), "unexpected err: {err}");

        let malformed_script = write_exec_script(
            dir.path(),
            "helper-flash-bad",
            "#!/bin/sh\ncat >/dev/null\nprintf 'not-json\\n'\nexit 0\n",
        );
        let err = flash_with_helper(&malformed_script, &req, None, |_| true).unwrap_err();
        assert!(err.contains("格式无效"), "unexpected err: {err}");
    }

    #[cfg(unix)]
    #[test]
    fn dropping_firmware_updater_kills_and_reaps_running_helper_child() {
        let dir = tempfile::tempdir().unwrap();
        let pid_file = dir.path().join("flash.pid");
        let helper = write_exec_script(
            dir.path(),
            "helper-flash-long",
            &format!(
                r#"#!/bin/sh
cat >/dev/null
echo $$ > "{pid}"
printf '{{"event":"progress","phase":"backing_up","completed":1,"total":100,"backup_dir":null}}\n'
exec sleep 60
"#,
                pid = pid_file.display(),
            ),
        );

        let port = BootloaderPort {
            path: "/dev/cu.usbmodem-test-1".into(),
            vid: 0x303a,
            pid: 0x1001,
            serial_number: Some("AABBCC112233".into()),
            manufacturer: Some("Espressif".into()),
            product: None,
        };
        let mut updater = FirmwareUpdater::default();
        updater.projection.device_reserved = true;
        updater.projection.ports = vec![port.clone()];
        updater.projection.selected_port = Some(port.path);
        updater.downloaded = Some(DownloadedFirmware {
            path: dir.path().join("fw.bin"),
            sha256: "bbb".into(),
            digest_verified: true,
            size: 24,
        });

        updater.install_with_helper(dir.path(), helper).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while updater.projection.phase != "backing_up" && Instant::now() < deadline {
            updater.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(updater.projection.phase, "backing_up");

        let pid: i32 = fs::read_to_string(&pid_file)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(mi_macos::is_process_alive(pid));

        // Dropping updater must kill AND reap the child process immediately.
        drop(updater);

        let reap_deadline = Instant::now() + Duration::from_secs(2);
        while mi_macos::is_process_alive(pid) && Instant::now() < reap_deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            !mi_macos::is_process_alive(pid),
            "helper child pid {pid} still alive after FirmwareUpdater drop"
        );
    }
}
