//! The Windows file picker and opening https links in the default browser.
use qm_service::{ErrorKind, QmError, QmResult};
use serde::Deserialize;
use std::path::PathBuf;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_CANCELLED, E_FAIL, HWND};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem,
    ShellExecuteW, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST,
    FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// What the file picker offers.
#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct PickRequest {
    /// Pick folders instead of files.
    pub folders: bool,
    pub multiple: bool,
    /// Files only: the one file type offered.
    pub filter: Option<PickFilter>,
}

#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct PickFilter {
    pub name: String,
    /// Without the dot, e.g. `zip`.
    pub extensions: Vec<String>,
}

const MSG_PICKER: &str = "Could not open the file picker.";
const MSG_LINK: &str = "Could not open the link.";

/// Runs `f` on a new thread with COM in a single-threaded apartment, as the shell needs.
fn on_sta_thread<T: Send + 'static>(
    f: impl FnOnce() -> windows::core::Result<T> + Send + 'static,
    msg: &'static str,
) -> QmResult<T> {
    let joined = std::thread::Builder::new()
        .name("qm-shell".into())
        .spawn(move || {
            // SAFETY: balanced by CoUninitialize on this thread when it succeeded.
            let init =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            init.ok()?;
            let result = f();
            // SAFETY: matches the successful CoInitializeEx above.
            unsafe { CoUninitialize() };
            result
        })
        .map_err(|e| QmError::new(ErrorKind::Internal, msg).with_details(e.to_string()))?
        .join();
    match joined {
        Ok(result) => {
            result.map_err(|e| QmError::new(ErrorKind::Internal, msg).with_details(e.to_string()))
        }
        Err(_) => {
            Err(QmError::new(ErrorKind::Internal, msg).with_details("the shell thread panicked"))
        }
    }
}

/// Shows the open dialog over `owner` (a raw HWND) and returns the picked paths; empty when
/// the user cancelled. Blocks until the dialog closes.
pub fn pick(owner: isize, req: PickRequest) -> QmResult<Vec<String>> {
    on_sta_thread(
        move || pick_on_this_thread(HWND(owner as *mut _), &req),
        MSG_PICKER,
    )
}

fn pick_on_this_thread(owner: HWND, req: &PickRequest) -> windows::core::Result<Vec<String>> {
    // SAFETY: COM is initialized on this thread by `on_sta_thread`.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST;
        options |= if req.folders {
            FOS_PICKFOLDERS
        } else {
            FOS_FILEMUSTEXIST
        };
        if req.multiple {
            options |= FOS_ALLOWMULTISELECT;
        }
        dialog.SetOptions(options)?;
        if let (false, Some(filter)) = (req.folders, &req.filter) {
            set_filter(&dialog, &filter.name, &filter_spec(&filter.extensions))?;
        }
        if !show(&dialog, owner)? {
            return Ok(Vec::new());
        }
        let items = dialog.GetResults()?;
        let mut paths = Vec::new();
        for i in 0..items.GetCount()? {
            paths.push(item_path(&items.GetItemAt(i)?)?);
        }
        Ok(paths)
    }
}

/// Shows the save dialog over `owner` for one file type, starting at `file_name`; the chosen
/// path, `None` when the user cancelled. Overwriting asks first.
pub fn save(
    owner: isize,
    filter_name: &'static str,
    extension: &'static str,
    file_name: String,
) -> QmResult<Option<PathBuf>> {
    on_sta_thread(
        move || {
            // SAFETY: COM is initialized on this thread by `on_sta_thread`.
            unsafe {
                let dialog: IFileSaveDialog =
                    CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
                dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM)?;
                set_filter(&dialog, filter_name, &format!("*.{extension}"))?;
                dialog.SetDefaultExtension(&HSTRING::from(extension))?;
                dialog.SetFileName(&HSTRING::from(file_name))?;
                if !show(&dialog, HWND(owner as *mut _))? {
                    return Ok(None);
                }
                item_path(&dialog.GetResult()?).map(|p| Some(PathBuf::from(p)))
            }
        },
        MSG_PICKER,
    )
}

/// Offers one file type; `spec` is like `*.zip;*.7z`.
unsafe fn set_filter(dialog: &IFileDialog, name: &str, spec: &str) -> windows::core::Result<()> {
    let name = HSTRING::from(name);
    let spec = HSTRING::from(spec);
    // SAFETY: both strings outlive the call, which copies them.
    unsafe {
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
            pszName: PCWSTR(name.as_ptr()),
            pszSpec: PCWSTR(spec.as_ptr()),
        }])
    }
}

/// Runs the dialog modally; false when the user cancelled.
unsafe fn show(dialog: &IFileDialog, owner: HWND) -> windows::core::Result<bool> {
    // SAFETY: called on the dialog's own STA thread.
    match unsafe { dialog.Show(Some(owner)) } {
        Ok(()) => Ok(true),
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(false),
        Err(e) => Err(e),
    }
}

/// The file system path of a picked item.
unsafe fn item_path(item: &IShellItem) -> windows::core::Result<String> {
    // SAFETY: the returned string is copied, then freed with the COM allocator it came from.
    unsafe {
        let raw = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0 as *const _));
        path.map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))
    }
}

/// `*.zip;*.7z` from `["zip", "7z"]`.
fn filter_spec(extensions: &[String]) -> String {
    extensions
        .iter()
        .map(|e| format!("*.{e}"))
        .collect::<Vec<_>>()
        .join(";")
}

/// The link as the shell gets it, when it is an https URL with a host; the only links the
/// launcher opens.
pub fn https_url(href: &str) -> Option<tauri::Url> {
    let url = tauri::Url::parse(href).ok()?;
    (url.scheme() == "https" && url.host_str().is_some_and(|h| !h.is_empty())).then_some(url)
}

/// Opens an https link in the default browser; anything else is refused.
pub fn open_url(href: &str) -> QmResult<()> {
    let Some(url) = https_url(href) else {
        return Err(QmError::new(ErrorKind::InvalidInput, MSG_LINK)
            .with_details("Only https links are opened."));
    };
    let url = HSTRING::from(url.as_str());
    on_sta_thread(
        move || {
            // SAFETY: plain call with valid wide strings that outlive it.
            let code = unsafe {
                ShellExecuteW(
                    None,
                    &HSTRING::from("open"),
                    &url,
                    None,
                    None,
                    SW_SHOWNORMAL,
                )
            };
            // Values of 32 and below are errors.
            if code.0 as isize > 32 {
                Ok(())
            } else {
                Err(windows::core::Error::new(
                    E_FAIL,
                    format!("ShellExecuteW returned {}", code.0 as isize),
                ))
            }
        },
        MSG_LINK,
    )
}

/// Opens a file in the program Windows has for its kind. The caller says which kinds are safe.
pub fn open_file(path: PathBuf) -> QmResult<()> {
    on_sta_thread(
        move || {
            let file = HSTRING::from(path.as_os_str());
            // SAFETY: the strings live through the call.
            let code = unsafe { ShellExecuteW(None, None, &file, None, None, SW_SHOWNORMAL) };
            // Values of 32 and below are errors.
            match code.0 as isize {
                33.. => Ok(()),
                code => Err(windows::core::Error::new(
                    E_FAIL,
                    format!("ShellExecuteW returned {code}"),
                )),
            }
        },
        "Could not open the file.",
    )
}

/// Opens a file in a program the user picked.
pub fn open_file_in(program: PathBuf, path: PathBuf) -> QmResult<()> {
    on_sta_thread(
        move || {
            let program = HSTRING::from(program.as_os_str());
            let mut file = std::ffi::OsString::from("\"");
            file.push(&path);
            file.push("\"");
            let file = HSTRING::from(file.as_os_str());
            // SAFETY: the strings live through the call.
            let code = unsafe { ShellExecuteW(None, None, &program, &file, None, SW_SHOWNORMAL) };
            // Values of 32 and below are errors.
            match code.0 as isize {
                33.. => Ok(()),
                code => Err(windows::core::Error::new(
                    E_FAIL,
                    format!("ShellExecuteW returned {code}"),
                )),
            }
        },
        "Could not open the file.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn https_url_accepts_only_https_with_a_host() {
        assert_eq!(
            https_url("HTTPS://Example.COM/A").map(|u| u.to_string()),
            Some("https://example.com/A".to_string())
        );
        assert!(https_url("https://gamiseus.github.io/wiki/#x").is_some());
        for bad in [
            "http://example.com",
            "file:///C:/Windows/notepad.exe",
            "javascript:alert(1)",
            "//evil.example/x",
            "C:\\Windows\\notepad.exe",
            "mailto:a@example.com",
            "https:",
            "",
        ] {
            assert!(https_url(bad).is_none(), "{bad}");
        }
    }
}
