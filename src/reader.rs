//! 阅读页：把内置的 HTML 阅读器交给浏览器打开。
//!
//! 优先使用**系统默认浏览器**（注册表 `UrlAssociations\http\UserChoice`）：
//! - Chromium 系（Chrome / Edge / Brave / Vivaldi …）→ `--app=` 应用窗口，无地址栏
//! - 其它浏览器 → 直接把 `file://` 地址交给它
//!
//! 只有拿不到默认浏览器时才回退到硬编码的 Chrome / Edge。

use std::path::{Path, PathBuf};

/// 随包附带的空白示例阅读器文件名，放在程序目录下。
pub const HTML_NAME: &str = "reader.html";

/// 程序所在目录（便携版把 reader.html 放在这里）。
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

/// 解析出实际要打开的 HTML 路径。
///
/// 顺序：设置里的路径 → 程序目录的 `reader.html` → `%APPDATA%\Xuanfudao\reader.html`。
/// 都没有时返回程序目录的候选路径，供界面提示「找不到」。
pub fn html_path(configured: &str) -> PathBuf {
    let raw = configured.trim();
    if !raw.is_empty() {
        return PathBuf::from(raw);
    }
    let beside = exe_dir().map(|dir| dir.join(HTML_NAME));
    if let Some(path) = beside.as_ref() {
        if path.is_file() {
            return path.clone();
        }
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        let path = PathBuf::from(roaming).join("Xuanfudao").join(HTML_NAME);
        if path.is_file() {
            return path;
        }
    }
    beside.unwrap_or_else(|| PathBuf::from(HTML_NAME))
}

/// 文件是否存在（岛上据此提示"找不到阅读器"）。
pub fn available(configured: &str) -> bool {
    html_path(configured).is_file()
}

/// 把本地路径转成浏览器能稳定识别的 `file:///` 地址。
///
/// 注意：不能直接用原始的中文路径——Chrome 解析 `--app=` 时遇到非 ASCII 会
/// 放弃应用窗口，退化成一个空白的新标签页。这里对每个非 ASCII 字节做
/// percent-encoding，ASCII 字符（字母数字、`-._~/:`）保持原样。
fn file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file:///");
    for byte in raw.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' | b':' => {
                out.push(*byte as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Chromium 系浏览器支持 `--app=` 应用窗口。
fn is_chromium(exe: &Path) -> bool {
    let name = exe
        .file_stem()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        name.as_str(),
        "chrome" | "chromium" | "msedge" | "brave" | "vivaldi" | "thorium" | "opera"
    )
}

/// 从 `"C:\...\chrome.exe" --single-argument %1` 这类注册表命令里取出 exe 路径。
fn parse_command_exe(command: &str) -> Option<PathBuf> {
    let c = command.trim();
    if c.is_empty() {
        return None;
    }
    if let Some(rest) = c.strip_prefix('"') {
        let end = rest.find('"')?;
        let exe = &rest[..end];
        if exe.is_empty() {
            None
        } else {
            Some(PathBuf::from(exe))
        }
    } else {
        c.split_whitespace().next().map(PathBuf::from)
    }
}

#[cfg(windows)]
fn reg_value_string(
    root: windows::Win32::System::Registry::HKEY,
    key: &str,
    value: &str,
) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::*;

    let key_w: Vec<u16> = key.encode_utf16().chain(std::iter::once(0)).collect();
    let val_w: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();

    let mut size = 0u32;
    unsafe {
        let rc = RegGetValueW(
            root,
            PCWSTR(key_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        );
        if rc.0 != 0 || size < 2 {
            return None;
        }
    }

    let mut buf = vec![0u16; (size as usize + 1) / 2];
    let mut size2 = (buf.len() * 2) as u32;
    unsafe {
        let rc = RegGetValueW(
            root,
            PCWSTR(key_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size2),
        );
        if rc.0 != 0 {
            return None;
        }
    }

    let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// 系统默认浏览器的可执行文件（读不到就返回 None，交给回退逻辑）。
fn default_browser_exe() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER};

        let progid = reg_value_string(
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\http\UserChoice",
            "ProgId",
        )?;
        let command = reg_value_string(
            HKEY_CLASSES_ROOT,
            &format!(r"{progid}\shell\open\command"),
            "",
        )?;
        parse_command_exe(&command)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// 用默认浏览器打开阅读器；返回错误文本供岛上提示。
pub fn open(configured: &str) -> Result<(), String> {
    let path = html_path(configured);
    if !path.is_file() {
        return Err(format!("找不到阅读器 {}", path.display()));
    }
    let url = file_url(&path);

    // 1) 系统默认浏览器优先，避免"默认是 Chrome 却用 Edge 打开"
    if let Some(exe) = default_browser_exe() {
        if exe.is_file() {
            let mut command = std::process::Command::new(&exe);
            if is_chromium(&exe) {
                command.arg(format!("--app={url}")).arg("--start-maximized");
            } else {
                command.arg(&url);
            }
            if crate::child_process::spawn(&mut command).is_ok() {
                return Ok(());
            }
        }
    }

    // 2) 回退：Chrome 优先，其次 Edge，都用应用窗口
    let candidates = [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];
    for exe in candidates {
        if Path::new(exe).is_file() {
            let mut command = std::process::Command::new(exe);
            command.arg(format!("--app={url}")).arg("--start-maximized");
            return crate::child_process::spawn(&mut command)
                .map(|_| ())
                .map_err(|e| format!("启动浏览器失败：{e}"));
        }
    }
    Err("没找到可用的浏览器".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_setting_falls_back_to_reader_html() {
        // 不再指向固定盘符：空设置必须解析到名为 reader.html 的路径
        for configured in ["", "  "] {
            let resolved = html_path(configured);
            assert_eq!(
                resolved.file_name(),
                Some(std::ffi::OsStr::new(HTML_NAME)),
                "空设置应回退到 {HTML_NAME}，实际 {resolved:?}"
            );
        }
    }

    #[test]
    fn configured_path_wins() {
        assert_eq!(
            html_path(r"D:\books\reader.html"),
            PathBuf::from(r"D:\books\reader.html")
        );
    }

    #[test]
    fn registry_command_parsing_handles_quotes_and_plain() {
        assert_eq!(
            parse_command_exe(r#""C:\Program Files\Google\Chrome\Application\chrome.exe" --single-argument %1"#),
            Some(PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"))
        );
        assert_eq!(
            parse_command_exe(r"C:\Windows\explorer.exe %1"),
            Some(PathBuf::from(r"C:\Windows\explorer.exe"))
        );
        assert_eq!(parse_command_exe(""), None);
    }

    #[test]
    fn file_url_percent_encodes_non_ascii() {
        // 中文路径必须编码，否则 Chrome 会忽略 --app
        assert_eq!(
            file_url(Path::new(r"D:\Books\藏书.html")),
            "file:///D:/Books/%E8%97%8F%E4%B9%A6.html"
        );
        // 纯 ASCII 路径保持原样
        assert_eq!(
            file_url(Path::new(r"C:\books\reader.html")),
            "file:///C:/books/reader.html"
        );
        // 空格要被编码
        assert_eq!(
            file_url(Path::new(r"C:\my books\a.html")),
            "file:///C:/my%20books/a.html"
        );
    }

    #[test]
    fn chromium_family_detection() {
        assert!(is_chromium(Path::new(r"C:\Program Files\Google\Chrome\Application\chrome.exe")));
        assert!(is_chromium(Path::new(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")));
        assert!(!is_chromium(Path::new(r"C:\Program Files\Mozilla Firefox\firefox.exe")));
    }
}
