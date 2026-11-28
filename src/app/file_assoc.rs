//! Cross-platform file association registration, `file://` URL decoding, and Default Apps helpers.

use std::path::PathBuf;

/// Primary document extensions advertised in Open With and Default Apps.
pub const PRIMARY_DOCUMENT_EXTENSIONS: &[&str] = &["md", "markdown", "txt", "json"];

/// Full list of file extensions handled by Ritepad's open/highlight pipeline.
pub const ALL_SUPPORTED_EXTENSIONS: &[&str] = &[
    "md", "markdown", "txt", "json", "rs", "py", "java", "cpp", "c", "h", "hpp", "js", "ts",
    "jsx", "tsx", "go", "cs", "html", "css", "sh", "sql",
];

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Decodes either a plain filesystem path or a `file://` URL passed by Finder/Explorer into a [`PathBuf`].
pub fn decode_open_target(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let Some(rest) = trimmed.strip_prefix("file://") else {
        return Some(PathBuf::from(trimmed));
    };

    let without_host = if let Some(after_localhost) = rest.strip_prefix("localhost/") {
        format!("/{after_localhost}")
    } else {
        rest.to_string()
    };

    let decoded = percent_decode_utf8(&without_host);
    #[cfg(target_os = "windows")]
    {
        // `file:///C:/foo.md` -> `C:/foo.md`; `file://server/share/foo.md` -> `\\server\share\foo.md`
        let bytes = decoded.as_bytes();
        if bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
            return Some(PathBuf::from(&decoded[1..]));
        }
        if !decoded.starts_with('/') {
            return Some(PathBuf::from(format!("\\\\{}", decoded.replace('/', "\\"))));
        }
    }
    Some(PathBuf::from(decoded))
}

#[cfg(target_os = "windows")]
fn to_wide_null(s: &str) -> Vec<u16> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn reg_set_sz(subkey: &str, value_name: Option<&str>, data: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, REG_SZ,
    };

    let wide_subkey = to_wide_null(subkey);
    let mut hkey: HKEY = std::ptr::null_mut();
    let status = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, wide_subkey.as_ptr(), &mut hkey) };
    if status != ERROR_SUCCESS {
        return Err(format!("Registry access failed (code {status})."));
    }

    let wide_name = value_name.map(to_wide_null);
    let wide_data = to_wide_null(data);
    let byte_len = (wide_data.len() * std::mem::size_of::<u16>()) as u32;
    let write_status = unsafe {
        let name_ptr = wide_name
            .as_ref()
            .map_or(std::ptr::null(), |buf| buf.as_ptr());
        RegSetValueExW(
            hkey,
            name_ptr,
            0,
            REG_SZ,
            wide_data.as_ptr() as *const u8,
            byte_len,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }

    if write_status != ERROR_SUCCESS {
        return Err(format!("Failed writing registry value (code {write_status})."));
    }
    Ok(())
}

/// Registers Ritepad as a valid file opener with the desktop environment (`HKCU` on Windows,
/// LaunchServices on macOS, or `~/.local/share/applications/ritepad.desktop` on Linux).
pub fn register_with_os() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe()
            .map_err(|_| "Could not locate Ritepad executable.".to_string())?;
        let exe_str = exe.to_string_lossy();
        let command = format!("\"{exe_str}\" \"%1\"");
        let icon = format!("{exe_str},0");

        reg_set_sz(r"Software\Classes\Ritepad.Document", None, "Ritepad Document")?;
        reg_set_sz(r"Software\Classes\Ritepad.Document\DefaultIcon", None, &icon)?;
        reg_set_sz(
            r"Software\Classes\Ritepad.Document\shell\open\command",
            None,
            &command,
        )?;

        reg_set_sz(
            r"Software\Classes\Applications\Ritepad.exe",
            Some("FriendlyAppName"),
            "Ritepad",
        )?;
        reg_set_sz(
            r"Software\Classes\Applications\Ritepad.exe\shell\open\command",
            None,
            &command,
        )?;
        for ext in ALL_SUPPORTED_EXTENSIONS {
            reg_set_sz(
                r"Software\Classes\Applications\Ritepad.exe\SupportedTypes",
                Some(&format!(".{ext}")),
                "",
            )?;
        }

        reg_set_sz(
            r"Software\Ritepad\Capabilities",
            Some("ApplicationName"),
            "Ritepad",
        )?;
        reg_set_sz(
            r"Software\Ritepad\Capabilities",
            Some("ApplicationDescription"),
            "Fast, lightweight Markdown, JSON and code editor",
        )?;

        for ext in PRIMARY_DOCUMENT_EXTENSIONS {
            let dot_ext = format!(".{ext}");
            reg_set_sz(
                &format!(r"Software\Classes\{dot_ext}\OpenWithProgids"),
                Some("Ritepad.Document"),
                "",
            )?;
            reg_set_sz(
                r"Software\Ritepad\Capabilities\FileAssociations",
                Some(&dot_ext),
                "Ritepad.Document",
            )?;
        }

        reg_set_sz(
            r"Software\RegisteredApplications",
            Some("Ritepad"),
            r"Software\Ritepad\Capabilities",
        )?;

        unsafe {
            use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
            SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
        }

        Ok("Registered Ritepad for Windows 'Open with' and Default Apps.".to_string())
    }

    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe()
            .map_err(|_| "Could not locate Ritepad executable.".to_string())?;
        if let Some(app_bundle) = exe
            .ancestors()
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        {
            let _ = std::process::Command::new("/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister")
                .arg("-f")
                .arg(app_bundle)
                .status();
            Ok("Refreshed macOS LaunchServices file associations for Ritepad.app.".to_string())
        } else {
            Ok("Install Ritepad.app to use Finder 'Open With' and 'Always Open With'.".to_string())
        }
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let exe = std::env::current_exe()
            .map_err(|_| "Could not locate Ritepad executable.".to_string())?;
        let apps_dir = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .ok_or_else(|| "Could not locate XDG data directory.".to_string())?
            .join("applications");
        std::fs::create_dir_all(&apps_dir)
            .map_err(|_| "Could not create desktop entry folder.".to_string())?;

        let desktop_path = apps_dir.join("ritepad.desktop");
        let desktop_content = format!(
            "[Desktop Entry]\nType=Application\nName=Ritepad\nComment=Fast, lightweight Markdown, JSON and code editor\nExec=\"{}\" %F\nIcon=ritepad\nTerminal=false\nCategories=Utility;TextEditor;Development;\nMimeType=text/markdown;text/x-markdown;text/plain;application/json;text/x-csrc;text/x-c++src;text/x-python;text/rust;application/javascript;text/html;text/css;application/sql;application/x-shellscript;\n",
            exe.display()
        );
        crate::engine::io::write_file_atomic(&desktop_path, &desktop_content)
            .map_err(|_| "Could not write desktop entry file.".to_string())?;
        let _ = std::process::Command::new("update-desktop-database")
            .arg(&apps_dir)
            .status();

        Ok("Registered Ritepad desktop entry for Linux 'Open With' menus.".to_string())
    }
}

/// Opens the OS Default Apps system settings page (Windows / Linux) or guides the user cleanly.
pub fn open_os_default_apps_settings() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let wide_op = to_wide_null("open");
        let wide_target = to_wide_null("ms-settings:defaultapps");
        let rc = unsafe {
            use windows_sys::Win32::UI::Shell::ShellExecuteW;
            use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
            ShellExecuteW(
                std::ptr::null_mut(),
                wide_op.as_ptr(),
                wide_target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (rc as usize) <= 32 {
            return Err("Could not open Windows Default Apps settings.".to_string());
        }
        Ok("Opened Windows Default Apps settings.".to_string())
    }

    #[cfg(target_os = "macos")]
    {
        Ok("In Finder, right-click any .md/.txt/.json file -> Get Info -> Open with -> select Ritepad -> Change All.".to_string())
    }

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if std::process::Command::new("xdg-mime")
            .args(["default", "ritepad.desktop", "text/markdown", "text/x-markdown"])
            .status()
            .is_ok_and(|s| s.success())
        {
            Ok("Set Ritepad as the default opener for Markdown files via xdg-mime.".to_string())
        } else {
            Ok("Use your file manager's Properties -> Open With to set Ritepad as default.".to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_open_target_handles_plain_paths_and_file_urls() {
        assert_eq!(decode_open_target(""), None);
        assert_eq!(
            decode_open_target("notes/readme.md"),
            Some(PathBuf::from("notes/readme.md"))
        );

        #[cfg(target_os = "windows")]
        assert_eq!(
            decode_open_target("file:///C:/Users/Test%20User/my%20note.md"),
            Some(PathBuf::from("C:/Users/Test User/my note.md"))
        );

        #[cfg(not(target_os = "windows"))]
        assert_eq!(
            decode_open_target("file:///Users/test/my%20note.md"),
            Some(PathBuf::from("/Users/test/my note.md"))
        );
    }
}
