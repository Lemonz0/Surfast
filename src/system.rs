//! Dialogs, processes, secrets and graphics drivers of Windows.

use std::{
    ffi::c_void,
    path::Path,
    ptr,
    sync::mpsc::{Sender, channel},
    thread,
};

use windows::{
    Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
    },
    Win32::{
        Foundation::{
            CloseHandle, E_FAIL, ERROR_ACCOUNT_RESTRICTION, ERROR_CANCELLED, ERROR_LOGON_FAILURE,
            GlobalFree, HANDLE, HLOCAL, HWND, LPARAM, LocalFree, STILL_ACTIVE, WIN32_ERROR,
        },
        Graphics::{
            Direct3D::D3D_FEATURE_LEVEL_11_0,
            Direct3D12::{D3D12CreateDevice, ID3D12Device},
            Dxgi::{
                CreateDXGIFactory1, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1,
                IDXGIFactory6,
            },
        },
        Networking::WinInet::{
            HTTP_QUERY_FLAG_NUMBER, HTTP_QUERY_STATUS_CODE, HttpQueryInfoW,
            INTERNET_FLAG_NO_CACHE_WRITE, INTERNET_FLAG_NO_COOKIES, INTERNET_FLAG_NO_UI,
            INTERNET_FLAG_RELOAD, INTERNET_OPEN_TYPE_PRECONFIG, INTERNET_OPTION_HTTP_DECODING,
            InternetCloseHandle, InternetOpenUrlW, InternetOpenW, InternetReadFile,
            InternetSetOptionW,
        },
        Security::{
            Authentication::Identity::{GetUserNameExW, NameSamCompatible},
            Credentials::{
                CRED_PACK_PROTECTED_CREDENTIALS, CREDUI_INFOW, CREDUIWIN_ENUMERATE_CURRENT_USER,
                CredUIPromptForWindowsCredentialsW, CredUnPackAuthenticationBufferW,
            },
            Cryptography::{
                CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
            },
            LOGON32_LOGON_INTERACTIVE, LOGON32_PROVIDER_DEFAULT, LogonUserW,
        },
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
                CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            },
            DataExchange::{
                CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW,
                SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
            Threading::{
                GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
            WinRT::IUserConsentVerifierInterop,
        },
        UI::{
            Shell::{
                Common::COMDLG_FILTERSPEC, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog,
                FileSaveDialog, IFileDialog, IShellItem, SHCreateItemFromParsingName,
                SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{
                EnumWindows, GA_ROOTOWNER, GetAncestor, GetWindowThreadProcessId, IsWindowVisible,
                SetForegroundWindow,
            },
        },
    },
    core::{BOOL, Error, HSTRING, Interface, Owned, PCWSTR, PWSTR, Result, factory, h, w},
};

/// Loads the DirectX driver in the background, which stays until the result is dropped. The Vulkan
/// driver of NVIDIA shows its pictures through DirectX, and would only load that after everything
/// else, which takes about 130 ms.
pub fn warm_up_graphics() -> Sender<()> {
    let (keep, dropped) = channel();
    thread::spawn(move || {
        // On failure the window only shows later.
        let device = nvidia_device();
        let _ = dropped.recv();
        drop(device);
    });
    keep
}

fn nvidia_device() -> Result<Option<ID3D12Device>> {
    const NVIDIA: u32 = 0x10de;
    let mut device = None;
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory1()?;
        // The one that draws the window, see `main`.
        let gpu: IDXGIAdapter1 =
            factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)?;
        if gpu.GetDesc1()?.VendorId == NVIDIA {
            D3D12CreateDevice(&gpu, D3D_FEATURE_LEVEL_11_0, &mut device)?;
        }
    }
    Ok(device)
}

/// Closing it also closes what was opened with it.
struct Session(*mut c_void);

impl Drop for Session {
    fn drop(&mut self) {
        let _ = unsafe { InternetCloseHandle(self.0) };
    }
}

/// Gets what is at this address, which may take long. Uses the proxy and the certificates of Windows.
pub fn download(url: &str) -> Result<Vec<u8>> {
    let opened = |handle: *mut c_void| {
        if handle.is_null() {
            return Err(Error::from_thread());
        }
        Ok(handle)
    };
    // Windows would also ask for "deflate" by itself, but can't read what some servers send then.
    let gzip = h!("Accept-Encoding: gzip");
    let flags = INTERNET_FLAG_RELOAD
        | INTERNET_FLAG_NO_CACHE_WRITE
        | INTERNET_FLAG_NO_COOKIES
        | INTERNET_FLAG_NO_UI;
    let mut data = Vec::new();
    unsafe {
        let proxy = INTERNET_OPEN_TYPE_PRECONFIG.0;
        let session = InternetOpenW(w!("Mozilla/5.0"), proxy, None, None, 0);
        let session = Session(opened(session)?);
        let yes = 1u32;
        let decode = Some(ptr::from_ref(&yes).cast());
        InternetSetOptionW(Some(session.0), INTERNET_OPTION_HTTP_DECODING, decode, 4)?;
        let url = HSTRING::from(url);
        let answer = opened(InternetOpenUrlW(session.0, &url, Some(gzip), flags, None))?;
        let (mut status, mut size) = (0u32, 4);
        HttpQueryInfoW(
            answer,
            HTTP_QUERY_STATUS_CODE | HTTP_QUERY_FLAG_NUMBER,
            Some(ptr::from_mut(&mut status).cast()),
            &mut size,
            None,
        )?;
        if status != 200 {
            return Err(Error::new(E_FAIL, format!("the server answered {status}")));
        }
        let mut part = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0;
            InternetReadFile(
                answer,
                part.as_mut_ptr().cast(),
                part.len() as u32,
                &mut read,
            )?;
            if read == 0 {
                return Ok(data);
            }
            data.extend_from_slice(&part[..read as usize]);
        }
    }
}

/// What a dialog asks for.
#[derive(Clone, Copy, PartialEq)]
pub enum Pick {
    Folder,
    /// Where to save a file.
    Save,
    /// The file of an extension.
    Extension,
}

/// Asks for a file or folder, starting at `path`. Calls `done` from another thread, with `None` if the
/// dialog was closed.
pub fn ask(
    window: HWND,
    path: String,
    pick: Pick,
    done: impl FnOnce(Option<String>) + Send + 'static,
) {
    let window = window.0 as usize;
    thread::spawn(move || {
        let picked = dialog(HWND(window as _), Path::new(&path), pick);
        // Closing it counts as an error too.
        done(picked.ok());
    });
}

fn dialog(window: HWND, path: &Path, pick: Pick) -> Result<String> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let kind = if pick == Pick::Save {
            &FileSaveDialog
        } else {
            &FileOpenDialog
        };
        let dialog: IFileDialog = CoCreateInstance(kind, None, CLSCTX_INPROC_SERVER)?;
        let mut start = Some(path);
        let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
        if pick == Pick::Folder {
            options |= FOS_PICKFOLDERS;
        } else if pick == Pick::Extension {
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: w!("Extensions"),
                pszSpec: w!("*.crx;*.zip"),
            }])?;
        } else {
            start = path.parent();
            if let Some(name) = path.file_name() {
                dialog.SetFileName(&HSTRING::from(name))?;
            }
            // For a new name without one.
            if let Some(extension) = path.extension() {
                dialog.SetDefaultExtension(&HSTRING::from(extension))?;
            }
        }
        dialog.SetOptions(options)?;
        // It may not exist yet, and then the dialog starts elsewhere.
        if let Some(start) = start
            && let Ok(start) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start), None)
        {
            dialog.SetFolder(&start)?;
        }
        dialog.Show(Some(window))?;
        let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let text = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        Ok(text?)
    }
}

pub fn base64(data: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in data.chunks(3) {
        let bits = (0..3).fold(0, |bits, i| {
            bits << 8 | *three.get(i).unwrap_or(&0) as usize
        });
        for i in 0..4 {
            out.push(match i <= three.len() {
                true => DIGITS[bits >> (18 - 6 * i) & 63] as char,
                false => '=',
            });
        }
    }
    out
}

/// Encrypts a password for this user of Windows. Only works again together with the same `site`.
pub fn protect(password: &str, site: &str) -> Result<Vec<u8>> {
    crypt(password.as_bytes(), site, true)
}

pub fn unprotect(secret: &[u8], site: &str) -> Result<String> {
    Ok(String::from_utf8(crypt(secret, site, false)?)?)
}

fn crypt(data: &[u8], site: &str, encrypt: bool) -> Result<Vec<u8>> {
    // Neither function writes to its input.
    let blob = |bytes: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let (data, site, mut out) = (blob(data), blob(site.as_bytes()), Default::default());
    let (site, quiet) = (Some(&raw const site), CRYPTPROTECT_UI_FORBIDDEN);
    unsafe {
        if encrypt {
            CryptProtectData(&data, None, site, None, None, quiet, &mut out)?;
        } else {
            CryptUnprotectData(&data, None, site, None, None, quiet, &mut out)?;
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        Ok(bytes)
    }
}

/// Lets Windows check that the user is there: by face, finger or PIN, or by the password of the
/// account on a PC without these. Calls `done` from another thread, with what to tell if it failed.
pub fn verify(window: HWND, done: impl FnOnce(std::result::Result<(), String>) + Send + 'static) {
    let window = window.0 as usize;
    thread::spawn(move || {
        let window = HWND(window as _);
        let is_user = hello(window).and_then(|result| match result {
            UserConsentVerificationResult::DeviceNotPresent
            | UserConsentVerificationResult::NotConfiguredForUser
            | UserConsentVerificationResult::DisabledByPolicy => account_password(window),
            result => Ok(result == UserConsentVerificationResult::Verified),
        });
        done(match is_user {
            Ok(true) => Ok(()),
            Ok(false) => Err("Windows could not confirm that it is you.".into()),
            Err(error) => Err(format!("Windows could not ask who you are: {error}")),
        });
    });
}

const WHY: &HSTRING = h!("To use a password saved in Surfast");

fn hello(window: HWND) -> Result<UserConsentVerificationResult> {
    // Gives the operation the type that the function without a window has.
    fn ask<T: Interface>(window: HWND, _: fn(&HSTRING) -> Result<T>) -> Result<T> {
        let verifier = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
        unsafe { verifier.RequestVerificationForWindowAsync(window, WHY) }
    }
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    // Without this, Windows would show that it is not set up.
    if UserConsentVerifier::CheckAvailabilityAsync()?.join()?
        != UserConsentVerifierAvailability::Available
    {
        return Ok(UserConsentVerificationResult::NotConfiguredForUser);
    }
    ask(window, UserConsentVerifier::RequestVerificationAsync)?.join()
}

/// Asks for the password of the user's account and tries it. Returns whether it is right.
fn account_password(window: HWND) -> Result<bool> {
    let mut name = [0; 512];
    let mut size = name.len() as u32;
    // As PC\user, and never the name from the dialog, as that may be another user.
    if !unsafe { GetUserNameExW(NameSamCompatible, Some(PWSTR(name.as_mut_ptr())), &mut size) } {
        return Err(Error::from_thread());
    }
    let name = String::from_utf16_lossy(&name[..size as usize]);
    let (domain, user) = name.split_once('\\').unwrap_or((".", &name));
    let (domain, user) = (HSTRING::from(domain), HSTRING::from(user));
    let info = CREDUI_INFOW {
        cbSize: size_of::<CREDUI_INFOW>() as u32,
        hwndParent: window,
        pszMessageText: PCWSTR(WHY.as_ptr()),
        pszCaptionText: w!("Make sure it's you"),
        ..Default::default()
    };
    let mut before = 0;
    for _ in 0..3 {
        let (mut package, mut data, mut length) = (0, std::ptr::null_mut(), 0);
        let mut password = [0; 512];
        let mut other = [0; 1024];
        let (mut size, mut name_size) = (password.len() as u32, other.len() as u32);
        let mut token = HANDLE::default();
        let tried = unsafe {
            let result = CredUIPromptForWindowsCredentialsW(
                Some(&info),
                before,
                &mut package,
                None,
                0,
                &mut data,
                &mut length,
                None,
                CREDUIWIN_ENUMERATE_CURRENT_USER,
            );
            if result == ERROR_CANCELLED.0 {
                return Ok(false);
            }
            WIN32_ERROR(result).ok()?;
            let read = CredUnPackAuthenticationBufferW(
                CRED_PACK_PROTECTED_CREDENTIALS,
                data,
                length,
                Some(PWSTR(other.as_mut_ptr())),
                &mut name_size,
                None,
                None,
                Some(PWSTR(password.as_mut_ptr())),
                &mut size,
            );
            data.write_bytes(0, length as usize);
            CoTaskMemFree(Some(data));
            let tried = read.map(|()| {
                LogonUserW(
                    &user,
                    &domain,
                    PCWSTR(password.as_ptr()),
                    LOGON32_LOGON_INTERACTIVE,
                    LOGON32_PROVIDER_DEFAULT,
                    &mut token,
                )
            })?;
            if !token.is_invalid() {
                CloseHandle(token)?;
            }
            tried
        };
        let empty = password[0] == 0;
        // Not left out by the compiler, although nothing reads it again.
        password.fill(0);
        std::hint::black_box(&password);
        match tried {
            Ok(()) => return Ok(true),
            // Windows says so when an account has no password, once that turned out to be right.
            Err(error) if empty && error.code() == ERROR_ACCOUNT_RESTRICTION.to_hresult() => {
                return Ok(true);
            }
            Err(error) if error.code() == ERROR_LOGON_FAILURE.to_hresult() => {
                before = ERROR_LOGON_FAILURE.0;
            }
            Err(error) => return Err(error),
        }
    }
    Ok(false)
}

/// Copies a password, and keeps it out of the clipboard history and other devices.
pub fn copy_secret(window: HWND, text: &str) -> Result<()> {
    const TEXT: u32 = 13;
    unsafe fn put(format: u32, data: &[u16]) -> Result<()> {
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, size_of_val(data))?;
            let to = GlobalLock(memory).cast::<u16>();
            to.copy_from_nonoverlapping(data.as_ptr(), data.len());
            // Also fails if all went well.
            let _ = GlobalUnlock(memory);
            // From here on it belongs to Windows.
            SetClipboardData(format, Some(HANDLE(memory.0)))
                .inspect_err(|_| drop(GlobalFree(Some(memory))))?;
        }
        Ok(())
    }
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        OpenClipboard(Some(window))?;
        let copy = || -> Result<()> {
            EmptyClipboard()?;
            for name in [
                w!("ExcludeClipboardContentFromMonitorProcessing"),
                w!("CanIncludeInClipboardHistory"),
                w!("CanUploadToCloudClipboard"),
            ] {
                put(RegisterClipboardFormatW(name), &[0, 0])?;
            }
            put(TEXT, &text)
        };
        let copied = copy();
        CloseClipboard()?;
        copied
    }
}

/// Gives the keyboard to a dialog that the engine shows for `window`. Returns whether there is one.
pub fn focus_question(window: HWND) -> bool {
    unsafe extern "system" fn each(other: HWND, window: LPARAM) -> BOOL {
        let window = HWND(window.0 as _);
        let mut process = 0;
        // Dialogs of Windows belong to this process, those of the engine do not.
        let question = other != window
            && unsafe {
                GetWindowThreadProcessId(other, Some(&mut process));
                process != std::process::id()
                    && IsWindowVisible(other).as_bool()
                    && GetAncestor(other, GA_ROOTOWNER) == window
            };
        if question {
            let _ = unsafe { SetForegroundWindow(other) };
        }
        (!question).into()
    }
    // Finding one ends this early, which counts as an error.
    unsafe { EnumWindows(Some(each), LPARAM(window.0 as _)) }.is_err()
}

/// The path of the program that runs as the process with this id, empty if it has ended.
fn program(id: u32) -> Result<String> {
    let mut name = [0; 1024];
    let (mut size, mut code) = (name.len() as u32, 0);
    unsafe {
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id)?);
        GetExitCodeProcess(*process, &mut code)?;
        if code != STILL_ACTIVE.0 as u32 {
            return Ok(String::new());
        }
        let text = PWSTR(name.as_mut_ptr());
        QueryFullProcessImageNameW(*process, PROCESS_NAME_WIN32, text, &mut size)?;
    }
    Ok(String::from_utf16_lossy(&name[..size as usize]))
}

/// Whether a window of this browser runs as the process with this id.
pub fn is_open(id: u32) -> bool {
    // Windows gives the ids of ended processes to others.
    let own = std::env::current_exe().unwrap_or_default();
    program(id).is_ok_and(|name| Path::new(&name).file_name() == own.file_name())
}

/// Whether this copy of the browser has other windows, also private ones.
pub fn has_other_windows() -> bool {
    unsafe extern "system" fn each(window: HWND, _: LPARAM) -> BOOL {
        let (mut id, own) = (0, std::process::id());
        unsafe { GetWindowThreadProcessId(window, Some(&mut id)) };
        let same = || program(id).is_ok_and(|p| program(own).is_ok_and(|o| p == o));
        (id == own || !same()).into()
    }
    // Finding one ends this early, which counts as an error.
    unsafe { EnumWindows(Some(each), LPARAM(0)) }.is_err()
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };

    use super::*;

    #[test]
    fn downloads_only_what_is_there() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", server.local_addr().unwrap());
        let serve = thread::spawn(move || {
            for answer in [
                "200 OK\r\nContent-Length: 4\r\n\r\nabcd",
                "404 Not Found\r\nContent-Length: 4\r\n\r\nabcd",
            ] {
                let mut to = server.accept().unwrap().0;
                let _ = to.read(&mut [0; 4096]).unwrap();
                write!(to, "HTTP/1.1 {answer}").unwrap();
            }
        });
        let got = [(); 2].map(|()| download(&url).ok());
        assert_eq!(got, [Some(b"abcd".to_vec()), None]);
        serve.join().unwrap();
    }

    #[test]
    fn passwords_open_only_for_their_site() {
        let secret = protect("p\u{e4}ss", "https://a.example").unwrap();
        assert!(!secret.windows(2).any(|w| w == b"ss"));
        let open = |site| unprotect(&secret, site).ok();
        assert_eq!(open("https://a.example").as_deref(), Some("p\u{e4}ss"));
        assert_eq!(open("https://b.example"), None);
    }

    #[test]
    fn knows_its_own_process() {
        assert!(is_open(std::process::id()));
        assert!(!is_open(4), "Windows itself");
    }
}
