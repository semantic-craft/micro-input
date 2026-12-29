use std::os::unix::fs::OpenOptionsExt;
use std::{
    fs::{self, OpenOptions},
    io::Read,
    path::PathBuf,
};
pub(crate) const LIMIT: u64 = 4 * 1024 * 1024;
pub(crate) const NOT_REGULAR: &str = "本地文档不是常规文件；原文件保留";
pub(crate) const TOO_LARGE: &str = "本地文档超过 4 MiB；原文件保留";
#[cfg(unix)]
const O_NONBLOCK_FLAG: i32 = {
    #[cfg(target_os = "macos")]
    {
        0x0004
    }
    #[cfg(target_os = "linux")]
    {
        0o4000
    }
};

#[cfg(unix)]
const O_NOFOLLOW_FLAG: i32 = {
    #[cfg(target_os = "macos")]
    {
        0x0100
    }
    #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "x86")))]
    {
        0o400000
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        0o100000
    }
};
pub(crate) fn read(path: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(O_NOFOLLOW_FLAG | O_NONBLOCK_FLAG);
    let f = match options.open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let meta = f.metadata().map_err(|e| e.to_string())?;
    if !meta.file_type().is_file() {
        return Err(NOT_REGULAR.into());
    }
    let mut b = Vec::new();
    f.take(LIMIT + 1)
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() as u64 > LIMIT {
        return Err(TOO_LARGE.into());
    }
    Ok(Some(b))
}
pub(crate) struct Lock(PathBuf);
impl Lock {
    pub(crate) fn acquire(path: PathBuf) -> Result<Self, String> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(0o600).custom_flags(O_NOFOLLOW_FLAG);
        options
            .open(&path)
            .map_err(|_| "文档正在保存或上次保存中断；请检查 .lock 文件")?;
        Ok(Self(path))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
