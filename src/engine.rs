//! The only module that knows which page engine is in use.

use std::{
    cell::{Cell, RefCell},
    num::NonZeroIsize,
    path::{Path, PathBuf},
    rc::Rc,
    sync::mpsc::{Sender, channel},
    thread,
};

use crate::{
    address::HOME,
    ads::Blocker,
    extensions::Extension,
    history::Transfer,
    home::quote,
    look::is_dark,
    menu::{PageRow, plain},
    panels::Problem,
    passwords::Form,
    permission::{Access, Exception, Permission},
    report::Event,
    update,
};
use rust_glass::winit::raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler,
    BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    CallDevToolsProtocolMethodCompletedHandler, CapturePreviewCompletedHandler,
    ClearBrowsingDataCompletedHandler, ContentLoadingEventHandler,
    ContextMenuRequestedEventHandler, CoreWebView2CustomSchemeRegistration,
    CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler,
    DOMContentLoadedEventHandler, DevToolsProtocolEventReceivedEventHandler,
    DownloadStartingEventHandler, ExecuteScriptCompletedHandler, FaviconChangedEventHandler,
    FindActiveMatchIndexChangedEventHandler, FindMatchCountChangedEventHandler,
    FindStartCompletedHandler, FocusChangedEventHandler, FrameCreatedEventHandler,
    FrameWebMessageReceivedEventHandler, GetCookiesCompletedHandler, GetFaviconCompletedHandler,
    GetNonDefaultPermissionSettingsCompletedHandler, HistoryChangedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE,
        COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY,
        COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
        COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL,
        COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED,
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
        COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS, COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_STATE,
        COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
        COREWEBVIEW2_PERMISSION_STATE_DENY, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
        COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
        COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC, COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
        COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT, COREWEBVIEW2_WEB_ERROR_STATUS,
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET, COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED,
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED,
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE, COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT,
        COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN, COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
        CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2_2, ICoreWebView2_3,
        ICoreWebView2_8, ICoreWebView2_11, ICoreWebView2_13, ICoreWebView2_14, ICoreWebView2_15,
        ICoreWebView2_16, ICoreWebView2_19, ICoreWebView2_22, ICoreWebView2_25, ICoreWebView2_28,
        ICoreWebView2BrowserExtension, ICoreWebView2ContextMenuItemCollection,
        ICoreWebView2ContextMenuRequestedEventArgs, ICoreWebView2Deferral,
        ICoreWebView2DownloadOperation, ICoreWebView2DownloadStartingEventArgs,
        ICoreWebView2Environment, ICoreWebView2Environment8, ICoreWebView2Environment15,
        ICoreWebView2EnvironmentOptions, ICoreWebView2Find, ICoreWebView2Frame2,
        ICoreWebView2NavigationCompletedEventArgs2, ICoreWebView2PermissionRequestedEventArgs,
        ICoreWebView2PermissionRequestedEventArgs3, ICoreWebView2Profile, ICoreWebView2Profile2,
        ICoreWebView2Profile3, ICoreWebView2Profile4, ICoreWebView2Profile6, ICoreWebView2Profile7,
        ICoreWebView2WebMessageReceivedEventArgs, ICoreWebView2WebResourceRequestedEventArgs,
        ICoreWebView2WebResourceResponseReceivedEventArgs,
    },
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, PermissionRequestedEventHandler, ProcessFailedEventHandler,
    ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
    ServerCertificateErrorDetectedEventHandler, SetPermissionStateCompletedHandler,
    ShowSaveAsUICompletedHandler, SourceChangedEventHandler, StateChangedEventHandler,
    TrySuspendCompletedHandler, WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
    WebResourceResponseReceivedEventHandler, WindowCloseRequestedEventHandler, take_pwstr,
};
use windows::{
    Win32::{
        Foundation::{E_POINTER, HWND, S_OK},
        Globalization::{
            GetUserDefaultUILanguage, ISpellCheckerFactory, LCIDToLocaleName,
            LOCALE_ALLOW_NEUTRAL_NAMES, SpellCheckerFactory,
        },
        Graphics::{
            Gdi::{
                CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_DIFF, SetWindowRgn,
            },
            Imaging::{
                CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
                WICBitmapInterpolationModeFant, WICConvertBitmapSource,
                WICDecodeMetadataCacheOnDemand, WICRect,
            },
        },
        System::SystemServices::LOCALE_NAME_MAX_LENGTH,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize, IStream, STREAM_SEEK_END, STREAM_SEEK_SET,
            },
            Diagnostics::Debug::{RtlCaptureStackBackTrace, RtlPcToFileHeader},
            LibraryLoader::GetModuleHandleW,
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2},
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Input::KeyboardAndMouse::GetFocus, Shell::SHCreateMemStream,
            WindowsAndMessaging::IsChild,
        },
    },
    core::{HSTRING, Interface, Owned, PCWSTR, PWSTR, w},
};
pub use wry::http::{Request, Response};
use wry::{Rect, Result, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

pub enum PageEvent {
    /// The page is about to leave its address, or to load again.
    Starting,
    /// Part of the page has loaded, from 0 to 1.
    Loading(f32),
    /// Loading ended, also when it failed or was stopped.
    Loaded,
    /// The icon of the site as square RGBA pixels, if it has one.
    Icon(Option<Icon>),
    /// The page went to another address.
    Address,
    /// Whether back and forward are possible.
    History,
    /// This address was reached, though a server may still answer that there is no such page.
    Visited(String),
    /// The server answered the address with an error.
    Broken(String),
    /// The page was suspended, see [`Page::suspend`].
    Suspended,
    /// A call is going on, or the page uses the camera or microphone. Repeats while that lasts.
    InCall,
    Title(String),
    /// The match in view and how many there are, see [`Page::find`].
    Found(i32, i32),
    /// How the page at this address looks, see [`Page::capture`]. `None` if it asks for a password.
    Captured(String, Option<Pixels>),
    /// The page is drawn, see [`Page::painted`].
    Painted,
    /// The page was clicked with the right button, see [`Page::hand_over_menu`].
    Menu(PageMenu),
    /// A download started.
    Download(Download),
    /// A download waits for a place, see [`Rules::ask`].
    Save(Save),
    /// A download ended, stopped or goes on.
    DownloadChanged,
    /// The page wants this address in a new tab.
    OpenTab(String),
    /// The page wanted to open this address without a click, see [`Rules::popups`].
    Blocked(String),
    /// The page could not be loaded, or stopped working.
    Failed(Option<Problem>),
    /// Details about the certificate that was refused.
    Certificate(String),
    /// The whole engine stopped, and with it all pages.
    Stopped,
    /// The page asks whether to lose what was typed there, see [`Page::ask_to_close`].
    Unsaved,
    /// Whether the page may close now.
    MayClose(bool),
    /// Whether the reader view is open, see [`Page::reader`]. `None` if the page has no article.
    Reader(Option<bool>),
    /// The page of this site did something with a login form.
    Form(String, Form),
    /// Whether the page shows a password field, see [`Page::asks_for_password`].
    AsksForPassword(bool),
    /// The page asks for a permission.
    Ask(Ask),
    /// The answers that are kept for sites.
    Exceptions(Vec<Exception>),
    /// All extensions.
    Extensions(Vec<Extension>),
    /// The extension in this folder was added, or why not.
    ExtensionAdded(PathBuf, windows::core::Result<Extension>),
    /// How large the content of a pop-up is in pixels of the screen, see [`Page::show_popup`].
    Size([u32; 2]),
    /// A pop-up lost the keyboard or wants to be closed.
    Left,
    /// Whether the extension with this id is gone.
    ExtensionChanged(String, windows::core::Result<bool>),
}

/// What pages may do. Changes count for all pages at once.
#[derive(Default)]
pub struct Rules {
    /// Whether nothing of the pages is kept once the last private window is closed. Never changes.
    pub private: bool,
    /// Whether pages may open windows and tabs that nobody clicked for.
    pub popups: Cell<bool>,
    /// Whether to ask where each download goes.
    pub ask: Cell<bool>,
    /// Width and height of the icons of sites in pixels.
    pub icon_size: Cell<u32>,
    /// What to block and hide in pages.
    pub ads: Blocker,
}

/// What can be cleared from the page engine.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    History,
    Cache,
    /// Cookies and all else that sites have saved.
    Sites,
    /// What was typed in forms, except passwords.
    Forms,
}

pub struct Icon {
    pub pixels: Vec<u8>,
    /// The original.
    pub png: Vec<u8>,
    /// The address of the page that has it.
    pub url: String,
}

/// A picture as RGBA with its width and height.
pub struct Pixels(pub Vec<u8>, pub [u32; 2]);

/// Going here asks a page whether it may close. It never loads, so the page stays as it is.
const MAY_CLOSE: &str = "https://may-close.invalid/";

/// A function that watches login forms, or fills one in.
const LOGIN: &str = include_str!("login.js");

/// A function that hides ads.
const HIDE_ADS: &str = include_str!("ads.js");

/// Keeps ads out of the videos of YouTube.
const YOUTUBE: &str = include_str!("youtube.js");

pub struct Page(WebView);

pub struct Download(ICoreWebView2DownloadOperation);

impl Download {
    pub fn status(&self) -> windows::core::Result<Transfer> {
        let (mut url, mut path) = (PWSTR::null(), PWSTR::null());
        let (mut received, mut total) = (0, 0);
        let (mut state, mut reason, mut resumes) = Default::default();
        unsafe {
            self.0.State(&mut state)?;
            self.0.InterruptReason(&mut reason)?;
            self.0.CanResume(&mut resumes)?;
            self.0.BytesReceived(&mut received)?;
            self.0.TotalBytesToReceive(&mut total)?;
            self.0.Uri(&mut url)?;
            self.0.ResultFilePath(&mut path)?;
        }
        let state = match reason {
            _ if state == COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS => "active",
            _ if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => "done",
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => "blocked",
            // Some versions of the engine give the same reason for both.
            COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED
            | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => {
                if resumes.as_bool() {
                    "paused"
                } else {
                    "canceled"
                }
            }
            _ if resumes.as_bool() => "stopped",
            _ => "failed",
        };
        Ok(Transfer {
            url: take_pwstr(url),
            path: take_pwstr(path),
            state: state.into(),
            received,
            total: total.max(0),
        })
    }

    pub fn pause(&self) -> windows::core::Result<()> {
        unsafe { self.0.Pause() }
    }

    pub fn resume(&self) -> windows::core::Result<()> {
        unsafe { self.0.Resume() }
    }

    pub fn cancel(&self) -> windows::core::Result<()> {
        unsafe { self.0.Cancel() }
    }
}

/// A download that has not been given a place yet.
pub struct Save {
    args: ICoreWebView2DownloadStartingEventArgs,
    waits: ICoreWebView2Deferral,
}

impl Save {
    /// Where it goes without a choice.
    pub fn path(&self) -> windows::core::Result<String> {
        let mut path = PWSTR::null();
        unsafe { self.args.ResultFilePath(&mut path)? };
        Ok(take_pwstr(path))
    }

    /// Starts it at this place, or cancels it.
    pub fn finish(self, path: Option<&str>) -> windows::core::Result<Option<Download>> {
        unsafe {
            match path {
                Some(path) => self.args.SetResultFilePath(&HSTRING::from(path))?,
                None => self.args.SetCancel(true)?,
            }
            let download = self.args.DownloadOperation()?;
            self.waits.Complete()?;
            Ok(path.map(|_| Download(download)))
        }
    }
}

/// A permission that a page has asked for and waits for.
pub struct Ask {
    args: ICoreWebView2PermissionRequestedEventArgs,
    waits: ICoreWebView2Deferral,
    pub permission: Permission,
    /// The one that asks, which may be a frame in the page.
    pub site: String,
}

impl Ask {
    /// `Ask` refuses it this time. With `keep` the site gets the same answer from now on.
    pub fn answer(self, access: Access, keep: bool) -> windows::core::Result<()> {
        let args = self
            .args
            .cast::<ICoreWebView2PermissionRequestedEventArgs3>()?;
        unsafe {
            args.SetSavesInProfile(keep)?;
            args.SetState(match access {
                Access::Allow => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                Access::Ask | Access::Block => COREWEBVIEW2_PERMISSION_STATE_DENY,
            })?;
            self.waits.Complete()
        }
    }
}

/// The menu that a page asks for. The page waits until this is dropped.
pub struct PageMenu {
    args: ICoreWebView2ContextMenuRequestedEventArgs,
    waits: ICoreWebView2Deferral,
    webview: ICoreWebView2,
    /// How the selected word may be spelled, by the number of the row.
    words: Vec<(i32, String)>,
    pub rows: Vec<PageRow>,
    /// Where it was asked for, in pixels of the page.
    pub at: [i32; 2],
}

impl PageMenu {
    /// Does what the row with this number says.
    pub fn choose(self, id: i32) -> windows::core::Result<()> {
        let Some((_, word)) = self.words.iter().find(|(row, _)| *row == id) else {
            return unsafe { self.args.SetSelectedCommandId(id) };
        };
        let (webview, text) = (
            self.webview.clone(),
            format!(r#"{{"text":{}}}"#, quote(word)),
        );
        // The page takes no text while its menu is open.
        drop(self);
        devtools(&webview, "", "Input.insertText", &text, |_| Ok(()))
    }
}

impl Drop for PageMenu {
    fn drop(&mut self) {
        // It only fails if the page is gone.
        let _ = unsafe { self.waits.Complete() };
    }
}

fn page_rows(
    items: &ICoreWebView2ContextMenuItemCollection,
) -> windows::core::Result<Vec<PageRow>> {
    let (mut rows, mut count, mut line) = (Vec::new(), 0, false);
    unsafe { items.Count(&mut count)? };
    for i in 0..count {
        let (mut kind, mut id, mut enabled, mut checked) = Default::default();
        let [mut name, mut label, mut hint] = [PWSTR::null(); 3];
        let item = unsafe { items.GetValueAtIndex(i)? };
        unsafe { item.Kind(&mut kind)? };
        if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR {
            line = !rows.is_empty();
            continue;
        }
        unsafe {
            item.CommandId(&mut id)?;
            item.IsEnabled(&mut enabled)?;
            item.IsChecked(&mut checked)?;
            item.Name(&mut name)?;
            item.Label(&mut label)?;
            item.ShortcutKeyDescription(&mut hint)?;
        }
        rows.push(PageRow {
            id,
            name: take_pwstr(name),
            label: plain(&take_pwstr(label)),
            hint: take_pwstr(hint),
            enabled: enabled.as_bool(),
            checked: checked.as_bool(),
            line: std::mem::take(&mut line),
            rows: if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU {
                page_rows(&unsafe { item.Children()? })?
            } else {
                Vec::new()
            },
        });
    }
    Ok(rows)
}

/// How Windows would spell this word.
fn spellings(word: &str) -> windows::core::Result<Vec<String>> {
    let mut words = Vec::new();
    unsafe {
        let factory: ISpellCheckerFactory =
            CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)?;
        let checker = factory.CreateSpellChecker(&HSTRING::from(language()))?;
        let all = checker.Suggest(&HSTRING::from(word))?;
        let mut next = [PWSTR::null()];
        while all.Next(&mut next, None) == S_OK {
            words.push(take_pwstr(next[0]));
        }
    }
    words.retain(|w| w != word);
    Ok(words)
}

const PERMISSIONS: [(COREWEBVIEW2_PERMISSION_KIND, Permission); 6] = [
    (COREWEBVIEW2_PERMISSION_KIND_CAMERA, Permission::Camera),
    (
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
        Permission::Microphone,
    ),
    (
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
        Permission::Location,
    ),
    (
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
        Permission::Notifications,
    ),
    (
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
        Permission::Clipboard,
    ),
    (
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
        Permission::Downloads,
    ),
];

/// `None` for the others, which the engine handles itself.
fn permission(kind: COREWEBVIEW2_PERMISSION_KIND) -> Option<Permission> {
    let found = PERMISSIONS.iter().find(|(k, _)| *k == kind);
    found.map(|(_, permission)| *permission)
}

/// Reports the answers that are kept for sites.
fn list_exceptions(
    profile: &ICoreWebView2Profile4,
    done: impl FnOnce(PageEvent) + 'static,
) -> windows::core::Result<()> {
    let listed =
        GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(move |result, all| {
            result?;
            let all = all.ok_or(E_POINTER)?;
            let (mut count, mut found) = (0, Vec::new());
            unsafe { all.Count(&mut count)? };
            for i in 0..count {
                let (mut kind, mut state) = (
                    COREWEBVIEW2_PERMISSION_KIND::default(),
                    COREWEBVIEW2_PERMISSION_STATE::default(),
                );
                let mut site = PWSTR::null();
                unsafe {
                    let one = all.GetValueAtIndex(i)?;
                    one.PermissionKind(&mut kind)?;
                    one.PermissionState(&mut state)?;
                    one.PermissionOrigin(&mut site)?;
                }
                let site = crate::permission::site(&take_pwstr(site));
                let access = match state {
                    COREWEBVIEW2_PERMISSION_STATE_ALLOW => Access::Allow,
                    COREWEBVIEW2_PERMISSION_STATE_DENY => Access::Block,
                    _ => continue,
                };
                if let (Some(permission), Some(site)) = (permission(kind), site) {
                    found.push(Exception {
                        permission,
                        site,
                        access,
                    });
                }
            }
            done(PageEvent::Exceptions(found));
            Ok(())
        }));
    unsafe { profile.GetNonDefaultPermissionSettings(&listed) }
}

fn extension(from: &ICoreWebView2BrowserExtension) -> windows::core::Result<Extension> {
    let (mut id, mut name, mut on) = (PWSTR::null(), PWSTR::null(), Default::default());
    unsafe {
        from.Id(&mut id)?;
        from.Name(&mut name)?;
        from.IsEnabled(&mut on)?;
    }
    Ok(Extension {
        id: take_pwstr(id),
        name: take_pwstr(name),
        on: on.as_bool(),
    })
}

/// Gets all extensions from the engine.
fn list_extensions(
    profile: &ICoreWebView2Profile7,
    done: impl FnOnce(Vec<(ICoreWebView2BrowserExtension, Extension)>) + 'static,
) -> windows::core::Result<()> {
    let listed =
        ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, all| {
            result?;
            let all = all.ok_or(E_POINTER)?;
            let (mut count, mut found) = (0, Vec::new());
            unsafe { all.Count(&mut count)? };
            for i in 0..count {
                let one = unsafe { all.GetValueAtIndex(i)? };
                let about = extension(&one)?;
                found.push((one, about));
            }
            done(found);
            Ok(())
        }));
    unsafe { profile.GetBrowserExtensions(&listed) }
}

/// What to tell about a page that did not load. `None` if it is no problem, or the page of the
/// server or the engine says it already.
fn problem(error: COREWEBVIEW2_WEB_ERROR_STATUS, http_status: i32) -> Option<Problem> {
    Some(match error {
        // Also a refused connection, at first. With an HTTP status the server did answer.
        COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN if http_status == 0 => Problem::Unreachable,
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => Problem::Offline,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => Problem::NotFound,
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => Problem::TimedOut,
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE
        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET
        | COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE
        | COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => Problem::Unreachable,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT => {
            Problem::Certificate("It belongs to another site.")
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED => {
            Problem::Certificate("It is out of date, or the clock of this PC is wrong.")
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED => {
            Problem::Certificate("It was withdrawn by the one who issued it.")
        }
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => {
            Problem::Certificate("Nobody that Windows trusts has issued it.")
        }
        _ => return None,
    })
}

/// What a request is for, as block lists call it.
fn kind(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match context {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "sub_frame",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
        | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => "xmlhttprequest",
        _ => "other",
    }
}

/// How many files of each page are measured for the privacy report. Being told about one delays the
/// page by about 0.06 ms, which adds up on pages with hundreds of them.
const MEASURED: u32 = 100;

/// What was loaded, as [`kind`] says it, and how many bytes that took, compressed as it was sent.
/// `None` if the server did not say, or for the page itself.
fn size(
    args: &ICoreWebView2WebResourceResponseReceivedEventArgs,
) -> windows::core::Result<Option<(&'static str, u64)>> {
    let (request, response) = unsafe { (args.Request()?, args.Response()?) };
    let (mut method, mut status) = (PWSTR::null(), 0);
    unsafe {
        request.Method(&mut method)?;
        response.StatusCode(&mut status)?;
    }
    let method = take_pwstr(method);
    if !(200..300).contains(&status) || method == "HEAD" {
        return Ok(None);
    }
    let (asked, headers) = unsafe { (request.Headers()?, response.Headers()?) };
    // The event does not say what the request was for, but the engine tells that to the server.
    let asked = |name| {
        let mut value = PWSTR::null();
        let found = unsafe { asked.GetHeader(name, &mut value) };
        found.map_or(String::new(), |()| take_pwstr(value))
    };
    let kind = match &*asked(w!("Sec-Fetch-Dest")) {
        "iframe" | "frame" => "sub_frame",
        "style" => "stylesheet",
        "image" => "image",
        "audio" | "video" | "track" => "media",
        "font" => "font",
        "script" => "script",
        "empty" if method == "POST" && asked(w!("Sec-Fetch-Mode")) == "no-cors" => "ping",
        "empty" => "xmlhttprequest",
        _ => return Ok(None),
    };
    let mut length = PWSTR::null();
    let bytes = match unsafe { headers.GetHeader(w!("Content-Length"), &mut length) } {
        Ok(()) => take_pwstr(length).parse().ok(),
        // That is an answer without content.
        Err(_) => (status == 204).then_some(0),
    };
    Ok(bytes.map(|bytes| (kind, bytes)))
}

/// The running page engine.
pub struct Engine(ICoreWebView2Environment);

impl Engine {
    pub fn version(&self) -> windows::core::Result<String> {
        let mut version = PWSTR::null();
        unsafe { self.0.BrowserVersionString(&mut version)? };
        Ok(take_pwstr(version))
    }

    /// The bytes that this window and the processes of all pages use alone.
    pub fn memory(&self) -> windows::core::Result<usize> {
        let mut ids = vec![std::process::id()];
        unsafe {
            let all = self.0.cast::<ICoreWebView2Environment8>()?;
            let all = all.GetProcessInfos()?;
            let mut count = 0;
            all.Count(&mut count)?;
            for i in 0..count {
                let mut id = 0;
                all.GetValueAtIndex(i)?.ProcessId(&mut id)?;
                ids.push(id as u32);
            }
        }
        // One may have ended just now.
        Ok(ids.into_iter().filter_map(|id| memory(id).ok()).sum())
    }
}

fn memory(process: u32) -> windows::core::Result<usize> {
    let mut use_of = PROCESS_MEMORY_COUNTERS_EX2::default();
    let size = size_of_val(&use_of) as u32;
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process)?;
        let process = Owned::new(process);
        K32GetProcessMemoryInfo(*process, (&raw mut use_of).cast(), size).ok()?;
    }
    Ok(use_of.PrivateWorkingSetSize)
}

/// The icon in a PNG file as square RGBA pixels.
pub fn icon(png: &[u8], size: u32) -> windows::core::Result<Vec<u8>> {
    let png = unsafe { SHCreateMemStream(Some(png)) }.ok_or(E_POINTER)?;
    Ok(decode(&png, size, size)?.0)
}

/// The folder with cookies, cache and so on. Of a copy that was not installed it is next to the program,
/// and still has the name from before the browser was called Surfast, as extensions are known by their
/// folder.
pub fn profile() -> std::io::Result<PathBuf> {
    if let Some(folder) = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER") {
        return Ok(folder.into());
    }
    if update::is_installed()
        && let Some(folder) = std::env::var_os("LOCALAPPDATA")
    {
        return Ok(PathBuf::from(folder).join("Surfast"));
    }
    Ok(std::env::current_exe()?.with_file_name("rust-browser.exe.WebView2"))
}

/// What Edge offers when zooming.
const ZOOM: [f64; 17] = [
    0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0,
];

/// `steps` away from the zoom level closest to `now`. 0 is back to `normal`.
fn zoomed(now: f64, steps: i32, normal: f64) -> f64 {
    if steps == 0 {
        return normal;
    }
    let off = |i: &usize| (ZOOM[*i] - now).abs();
    let at = (0..ZOOM.len()).min_by(|a, b| off(a).total_cmp(&off(b)));
    let to = at.unwrap_or_default() as i32 + steps;
    ZOOM[to.clamp(0, ZOOM.len() as i32 - 1) as usize]
}

/// The parent of windows that are never shown.
struct MessageOnly;

impl HasWindowHandle for MessageOnly {
    fn window_handle(&self) -> std::result::Result<WindowHandle<'_>, HandleError> {
        const HWND_MESSAGE: NonZeroIsize = NonZeroIsize::new(-3).unwrap();
        let handle = Win32WindowHandle::new(HWND_MESSAGE);
        // SAFETY: always a valid parent.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

/// How the engine works. Must be the same for all windows, as they share its processes.
fn environment() -> webview2_com::Result<ICoreWebView2Environment> {
    let folder = profile().map_err(windows::core::Error::from)?;
    let own = CoreWebView2CustomSchemeRegistration::new("rust-browser".into());
    let options = CoreWebView2EnvironmentOptions::default();
    let (done, created) = channel();
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |result, environment| {
            let _ = done.send(result.and_then(|()| environment.ok_or(E_POINTER.into())));
            Ok(())
        },
    ));
    // SAFETY: nothing else uses the options yet.
    unsafe {
        own.set_has_authority_component(true);
        own.set_treat_as_secure(true);
        options.set_scheme_registrations(vec![Some(own.into())]);
        options.set_are_browser_extensions_enabled(true);
        // As `wry` does it: no menu over selected text, and no check of all addresses by Microsoft.
        options.set_additional_browser_arguments(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection".into(),
        );
        options.set_language(language());
        let options = ICoreWebView2EnvironmentOptions::from(options);
        CreateCoreWebView2EnvironmentWithOptions(
            None,
            &HSTRING::from(&*folder),
            &options,
            &handler,
        )?;
    }
    Ok(webview2_com::wait_with_pump(created)??)
}

/// Whether this runs inside a call of the engine, which then can't answer until it returns.
pub fn is_running() -> bool {
    let mut callers = [std::ptr::null_mut(); 250];
    let count = unsafe { RtlCaptureStackBackTrace(0, &mut callers, None) };
    let Ok(engine) = (unsafe { GetModuleHandleW(w!("EmbeddedBrowserWebView.dll")) }) else {
        return false;
    };
    callers[..count.into()].iter().any(|caller| {
        let mut module = std::ptr::null_mut();
        unsafe { RtlPcToFileHeader(*caller, &mut module) };
        module == engine.0
    })
}

/// The language of Windows, such as `en-US`.
fn language() -> String {
    let mut name = [0; LOCALE_NAME_MAX_LENGTH as usize];
    let language = unsafe { GetUserDefaultUILanguage() }.into();
    let length = unsafe { LCIDToLocaleName(language, Some(&mut name), LOCALE_ALLOW_NEUTRAL_NAMES) };
    String::from_utf16_lossy(&name[..(length.max(1) - 1) as usize])
}

/// Starts the engine's processes in the background, so the first page does not wait for them.
/// They stay until the result is dropped, or for as long as there are pages.
pub fn warm_up(private: bool) -> Sender<()> {
    let (keep, dropped) = channel();
    thread::spawn(move || {
        // `wry` does this too, but only after the engine needs it.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        // On failure the first page starts them, and reports what is wrong.
        let page = environment().map(|environment| {
            WebViewBuilder::new()
                .with_environment(environment)
                .with_visible(false)
                .with_incognito(private)
                .build_as_child(&MessageOnly)
        });
        let _ = dropped.recv();
        drop(page);
    });
    keep
}

/// Turns a picture into pixels, scaled to `width`. What is below `height` is cut off.
fn decode(picture: &IStream, width: u32, height: u32) -> windows::core::Result<Pixels> {
    unsafe {
        let wic: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder =
            wic.CreateDecoderFromStream(picture, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let whole = (h as u64 * width as u64 / w.max(1) as u64).max(1) as u32;
        let height = height.min(whole);
        let scaled = wic.CreateBitmapScaler()?;
        let mode = WICBitmapInterpolationModeFant;
        scaled.Initialize(&frame, width, whole, mode)?;
        let rgba = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &scaled)?;
        let top = WICRect {
            X: 0,
            Y: 0,
            Width: width as i32,
            Height: height as i32,
        };
        let mut pixels = vec![0; (width * height * 4) as usize];
        rgba.CopyPixels(&top, width * 4, &mut pixels)?;
        Ok(Pixels(pixels, [width, height]))
    }
}

/// Everything in a stream that is kept in memory.
fn read(stream: &IStream) -> windows::core::Result<Vec<u8>> {
    let (mut size, mut done) = (0, 0);
    unsafe {
        stream.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0; size as usize];
        stream
            .Read(bytes.as_mut_ptr().cast(), size as u32, Some(&mut done))
            .ok()?;
        bytes.truncate(done as usize);
        Ok(bytes)
    }
}

fn source(webview: Option<ICoreWebView2>) -> windows::core::Result<String> {
    let mut url = PWSTR::null();
    if let Some(webview) = webview {
        unsafe { webview.Source(&mut url)? };
    }
    Ok(take_pwstr(url))
}

/// Runs ads.js in a page.
fn hide_ads(webview: &ICoreWebView2, css: &str, watch: bool) -> windows::core::Result<()> {
    let script = format!("({HIDE_ADS})({},{watch})", quote(css));
    let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe { webview.ExecuteScript(&HSTRING::from(script), &done) }
}

/// Runs youtube.js in all pages from the next one on, or stops that. `added` is its number while it
/// does, and empty until the engine tells it.
fn skip_video_ads(
    webview: &ICoreWebView2,
    on: bool,
    added: &Rc<RefCell<Option<String>>>,
) -> windows::core::Result<()> {
    let id = added.borrow().clone();
    match id {
        None if on => {
            added.replace(Some(String::new()));
            let added = added.clone();
            let done = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
                move |result, id| {
                    added.replace(result.is_ok().then_some(id));
                    Ok(())
                },
            ));
            unsafe { webview.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(YOUTUBE), &done) }
        }
        Some(id) if !on && !id.is_empty() => {
            added.take();
            unsafe { webview.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(id)) }
        }
        _ => Ok(()),
    }
}

/// The text of a message from a script of the browser.
fn text(args: &ICoreWebView2WebMessageReceivedEventArgs) -> windows::core::Result<String> {
    let mut text = PWSTR::null();
    unsafe { args.TryGetWebMessageAsString(&mut text)? };
    Ok(take_pwstr(text))
}

/// Runs a script in the background part of the extension at `origin`, and then `done`.
fn in_background(
    webview: ICoreWebView2,
    origin: &str,
    script: String,
    done: impl FnOnce() -> windows::core::Result<()> + 'static,
) -> windows::core::Result<()> {
    let folder = format!("{origin}/");
    devtools(
        &webview.clone(),
        "",
        "Target.getTargets",
        "{}",
        move |all| {
            // shortcut: only the first one, some old extensions have a page in the background too
            let target = all.split('{').find(|target| {
                member(target, "url").starts_with(&folder) && member(target, "type") != "page"
            });
            let Some(target) = target.map(|target| member(target, "targetId")) else {
                return done();
            };
            let target = format!(r#"{{"targetId":"{target}","flatten":true}}"#);
            devtools(
                &webview.clone(),
                "",
                "Target.attachToTarget",
                &target,
                move |answer| {
                    let session = member(&answer, "sessionId").to_string();
                    if session.is_empty() {
                        return done();
                    }
                    let script = format!(r#"{{"expression":{}}}"#, quote(&script));
                    devtools(
                        &webview.clone(),
                        &session.clone(),
                        "Runtime.evaluate",
                        &script,
                        move |_| {
                            // It could not go to sleep otherwise.
                            let session = format!(r#"{{"sessionId":"{session}"}}"#);
                            devtools(
                                &webview,
                                "",
                                "Target.detachFromTarget",
                                &session,
                                |_| Ok(()),
                            )?;
                            done()
                        },
                    )
                },
            )
        },
    )
}

/// Asks the engine something in the protocol of its developer tools. The answer is JSON, and empty if
/// that failed. `session` says who is meant, if not the page.
fn devtools(
    webview: &ICoreWebView2,
    session: &str,
    method: &str,
    params: &str,
    done: impl FnOnce(String) -> windows::core::Result<()> + 'static,
) -> windows::core::Result<()> {
    let done =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
            done(result.map_or(String::new(), |()| answer))
        }));
    let [session, method, params] = [session, method, params].map(HSTRING::from);
    let webview = webview.cast::<ICoreWebView2_11>()?;
    unsafe { webview.CallDevToolsProtocolMethodForSession(&session, &method, &params, &done) }
}

/// The number or simple text with this name in the answer of [`devtools`].
fn member<'a>(json: &'a str, name: &str) -> &'a str {
    let rest = json
        .split_once(&format!(r#""{name}":"#))
        .map_or("", |(_, rest)| rest);
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    rest[..end].trim_matches('"')
}

/// Answers a request for one of the browser's own pages.
fn answer(
    environment: &ICoreWebView2Environment,
    args: &ICoreWebView2WebResourceRequestedEventArgs,
    url: &str,
    serve: &impl Fn(Request<Vec<u8>>) -> Response<Vec<u8>>,
) -> windows::core::Result<()> {
    let mut method = PWSTR::null();
    let asked = unsafe { args.Request()? };
    unsafe { asked.Method(&mut method)? };
    let mut request = Request::builder().method(&*take_pwstr(method)).uri(url);
    let mut from_browser = Default::default();
    unsafe {
        asked
            .Headers()?
            .Contains(w!("X-Rust-Browser"), &mut from_browser)?
    };
    if from_browser.as_bool() {
        request = request.header("X-Rust-Browser", "1");
    }
    // An error stands for no body.
    let body = unsafe { asked.Content() }.map_or(Ok(Vec::new()), |body| read(&body))?;
    let Ok(request) = request.body(body) else {
        return Ok(());
    };
    let response = serve(request);
    let headers = response.headers().iter();
    let headers =
        headers.filter_map(|(name, value)| Some(format!("{name}: {}", value.to_str().ok()?)));
    let headers = HSTRING::from(headers.collect::<Vec<_>>().join("\n"));
    let status = response.status();
    let reason = HSTRING::from(status.canonical_reason().unwrap_or_default());
    unsafe {
        let body = SHCreateMemStream(Some(response.body()));
        let status = status.as_u16().into();
        let response =
            environment.CreateWebResourceResponse(body.as_ref(), status, &reason, &headers)?;
        args.SetResponse(&response)
    }
}

impl Page {
    pub fn open(
        window: &impl HasWindowHandle,
        url: &str,
        bounds: Rect,
        rules: Rc<Rules>,
        on_event: impl Fn(PageEvent) + 'static,
        // Answers requests to `address::HOME`.
        serve: impl Fn(Request<Vec<u8>>) -> Response<Vec<u8>> + 'static,
        // Gets the key and whether it repeats. Returns true to keep it from the page.
        on_key: impl Fn(u32, bool) -> bool + 'static,
    ) -> Result<Self> {
        let environment = environment()?;
        let on_event = Rc::new(on_event);
        let [
            title,
            new_window,
            address,
            history,
            starting,
            content,
            ready,
            completed,
            call,
            frame_call,
            icon,
            found,
            download,
            blocked,
            failed,
            refused,
            crashed,
            ask,
            unsaved,
            stay,
        ] = [(); 20].map(|()| on_event.clone());
        let page = WebViewBuilder::new()
            .with_environment(environment.clone())
            .with_url(url)
            // Whoever shows it does that, as one that is made in advance must not take the keyboard.
            .with_focused(false)
            .with_incognito(rules.private)
            .with_bounds(bounds)
            .with_initialization_script(include_str!("calls.js"))
            .with_initialization_script_for_main_only(format!("({LOGIN})()"), true)
            .with_initialization_script_for_main_only("chrome.webview?.postMessage('ads')", true)
            .with_document_title_changed_handler(move |text| title(PageEvent::Title(text)))
            .build_as_child(window)?;

        // Unlike page load events, these also fire when a page changes its address without loading.
        let address = SourceChangedEventHandler::create(Box::new(move |webview, args| {
            let mut new_document = Default::default();
            if let Some(args) = args {
                unsafe { args.IsNewDocument(&mut new_document)? };
            }
            address(PageEvent::Address);
            // For a new document it is not known yet whether the address works.
            if !new_document.as_bool() {
                address(PageEvent::Visited(source(webview)?));
            }
            Ok(())
        }));
        let allowed = rules.clone();
        // Runs after the handler of `wry`, which refuses all windows.
        let new_window = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let (mut clicked, mut has_size) = Default::default();
            let mut url = PWSTR::null();
            unsafe {
                args.IsUserInitiated(&mut clicked)?;
                args.WindowFeatures()?.HasSize(&mut has_size)?;
                args.Uri(&mut url)?;
            }
            let url = take_pwstr(url);
            if !clicked.as_bool() && !allowed.popups.get() {
                blocked(PageEvent::Blocked(url));
                return Ok(());
            }
            // Popups with a size, such as sign-in windows, need the link to their opener.
            if has_size.as_bool() {
                return unsafe { args.SetHandled(false) };
            }
            new_window(PageEvent::OpenTab(url));
            Ok(())
        }));
        // Whether the engine shows its error page. A link that starts a download also ends with an
        // error, but the page stays. The engine tries again by itself without showing a new page.
        let error_page = Rc::new(Cell::new(false));
        let is_error = error_page.clone();
        // Where the tab goes. Everything else that is a document is in a frame.
        let target = Rc::new(RefCell::new(url.to_string()));
        let new_target = target.clone();
        let counter = rules.clone();
        // The subscription, and how many more files it is for.
        let listening = Rc::new(Cell::new((0, 0)));
        let listens = listening.clone();
        let loaded =
            WebResourceResponseReceivedEventHandler::create(Box::new(move |webview, args| {
                if let Some((kind, bytes)) = args.and_then(|args| size(&args).ok().flatten()) {
                    counter.ads.tell(Event::Loaded(kind, bytes));
                }
                let (token, left) = listens.get();
                if left > 1 {
                    listens.set((token, left - 1));
                } else if let Some(webview) = webview.filter(|_| token != 0) {
                    listens.set((0, 0));
                    let webview = webview.cast::<ICoreWebView2_2>()?;
                    unsafe { webview.remove_WebResourceResponseReceived(token)? };
                }
                Ok(())
            }));
        let private = rules.private;
        let skipper = rules.clone();
        let skips = Rc::default();
        let starting = NavigationStartingEventHandler::create(Box::new(move |webview, args| {
            let (Some(webview), Some(args)) = (webview, args) else {
                return Ok(());
            };
            let mut url = PWSTR::null();
            unsafe { args.Uri(&mut url)? };
            let url = take_pwstr(url);
            if url == MAY_CLOSE {
                unsafe { args.SetCancel(true)? };
                starting(PageEvent::MayClose(true));
                return Ok(());
            }
            // Before the page, as it must run first.
            skip_video_ads(&webview, skipper.ads.works_on(&url) == Some(true), &skips)?;
            new_target.replace(url);
            // Nothing is counted in private windows.
            if !private {
                let (mut token, _) = listening.get();
                if token == 0 {
                    let webview = webview.cast::<ICoreWebView2_2>()?;
                    unsafe { webview.add_WebResourceResponseReceived(&loaded, &mut token)? };
                }
                listening.set((token, MEASURED));
            }
            starting(PageEvent::Starting);
            starting(PageEvent::Loading(0.15));
            Ok(())
        }));
        let blocker = rules.clone();
        let requested = WebResourceRequestedEventHandler::create(Box::new(move |webview, args| {
            let (Some(webview), Some(args)) = (webview, args) else {
                return Ok(());
            };
            let (mut context, mut url) = (Default::default(), PWSTR::null());
            unsafe {
                args.ResourceContext(&mut context)?;
                args.Request()?.Uri(&mut url)?;
            }
            let url = take_pwstr(url);
            if url.starts_with(HOME) {
                return answer(&environment, &args, &url, &serve);
            }
            let document = context == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT;
            let (page, kind) = (source(Some(webview.clone()))?, kind(context));
            if document && url == *target.borrow() || !blocker.ads.blocks(&url, &page, kind) {
                return Ok(());
            }
            if document {
                // Leaves no empty box, if the page wrote the address of the frame in one of these ways.
                let short = url.split_once(':').map_or("", |(_, rest)| rest);
                let css = format!(
                    "[src={}],[src={}]{{display:none!important}}",
                    quote(&url),
                    quote(short)
                );
                hide_ads(&webview, &css, false)?;
            }
            // The engine shows an error in a frame without this.
            let status = if document { 200 } else { 403 };
            unsafe {
                let nothing =
                    environment.CreateWebResourceResponse(None, status, w!("Blocked"), w!(""))?;
                args.SetResponse(&nothing)?;
            }
            blocker.ads.tell(Event::Blocked { url, page, kind });
            Ok(())
        }));
        let ready = DOMContentLoadedEventHandler::create(Box::new(move |_, _| {
            ready(PageEvent::Loading(0.85));
            Ok(())
        }));
        let rules_icon = rules.clone();
        let icon_changed = FaviconChangedEventHandler::create(Box::new(move |webview, _| {
            let Some(webview) = webview else {
                return Ok(());
            };
            let (icon, icon_size) = (icon.clone(), rules_icon.icon_size.get());
            let url = source(Some(webview.clone()))?;
            let done = GetFaviconCompletedHandler::create(Box::new(move |result, png| {
                let found = result.and_then(|()| {
                    let png = png.ok_or(E_POINTER)?;
                    Ok(Icon {
                        pixels: decode(&png, icon_size, icon_size)?.0,
                        png: read(&png)?,
                        url,
                    })
                });
                icon(PageEvent::Icon(found.ok()));
                Ok(())
            }));
            unsafe {
                webview
                    .cast::<ICoreWebView2_15>()?
                    .GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &done)
            }
        }));
        let content = ContentLoadingEventHandler::create(Box::new(move |webview, args| {
            content(PageEvent::Loading(0.5));
            let mut error = Default::default();
            if let Some(args) = args {
                unsafe { args.IsErrorPage(&mut error)? };
            }
            is_error.set(error.as_bool());
            if !error.as_bool() {
                content(PageEvent::Failed(None));
                content(PageEvent::Visited(source(webview)?));
            }
            Ok(())
        }));
        let completed = NavigationCompletedEventHandler::create(Box::new(move |webview, args| {
            completed(PageEvent::Loaded);
            let mut status = 0;
            if let Some(args) = args {
                let mut error = Default::default();
                unsafe { args.WebErrorStatus(&mut error)? };
                let args = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>()?;
                unsafe { args.HttpStatusCode(&mut status)? };
                if error_page.get() {
                    failed(PageEvent::Failed(problem(error, status)));
                }
            }
            if status >= 400 {
                completed(PageEvent::Broken(source(webview)?));
            }
            Ok(())
        }));
        // The engine refuses the certificate itself, this only reads what is wrong with it.
        let certificate =
            ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let (mut subject, mut issuer) = (PWSTR::null(), PWSTR::null());
                unsafe {
                    let certificate = args.ServerCertificate()?;
                    certificate.Subject(&mut subject)?;
                    certificate.Issuer(&mut issuer)?;
                }
                let (subject, issuer) = (take_pwstr(subject), take_pwstr(issuer));
                let text = format!("Issued to {subject}\nIssued by {issuer}");
                refused(PageEvent::Certificate(text));
                Ok(())
            }));
        let process = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = Default::default();
            unsafe { args.ProcessFailedKind(&mut kind)? };
            match kind {
                COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => {
                    crashed(PageEvent::Stopped);
                }
                COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => {
                    crashed(PageEvent::Failed(Some(Problem::Crashed)));
                }
                // The engine starts the others again.
                _ => {}
            }
            Ok(())
        }));
        let permissions = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let (mut kind, mut url) = (Default::default(), PWSTR::null());
            unsafe {
                args.PermissionKind(&mut kind)?;
                args.Uri(&mut url)?;
            }
            let site = crate::permission::site(&take_pwstr(url));
            let (Some(permission), Some(site)) = (permission(kind), site) else {
                return Ok(());
            };
            let waits = unsafe { args.GetDeferral()? };
            ask(PageEvent::Ask(Ask {
                args,
                waits,
                permission,
                site,
            }));
            Ok(())
        }));
        let hider = rules.clone();
        let message = WebMessageReceivedEventHandler::create(Box::new(move |webview, args| {
            let (Some(webview), Some(args)) = (webview, args) else {
                return Ok(());
            };
            // The page may send anything, also what is no text.
            let Ok(message) = text(&args) else {
                return Ok(());
            };
            let mut url = PWSTR::null();
            unsafe { args.Source(&mut url)? };
            let url = take_pwstr(url);
            let site = crate::permission::site(&url);
            if message == "call" {
                call(PageEvent::InCall);
            } else if message == "ads" {
                if let Some((css, watch)) = hider.ads.hides(&url) {
                    hide_ads(&webview, &css, watch)?;
                }
            } else if let Some(size) = message.strip_prefix("size\n") {
                let mut size = size.lines().map(|n| n.parse().ok());
                if let (Some(Some(width)), Some(Some(height))) = (size.next(), size.next()) {
                    call(PageEvent::Size([width, height]));
                }
            } else if let Some(names) = message.strip_prefix("seen\n") {
                if let Some(css) = hider.ads.hides_too(&url, names) {
                    hide_ads(&webview, &css, false)?;
                }
            } else if let (Some(site), Some(form)) = (site, Form::read(&message)) {
                call(PageEvent::Form(site, form));
            }
            Ok(())
        }));
        // shortcut: misses calls in a frame inside a frame, use ICoreWebView2Frame7 if a site needs that
        let frames = FrameCreatedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let call = frame_call.clone();
            let message = FrameWebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                if args.is_some_and(|args| text(&args).is_ok_and(|text| text == "call")) {
                    call(PageEvent::InCall);
                }
                Ok(())
            }));
            unsafe {
                let frame = args.Frame()?.cast::<ICoreWebView2Frame2>()?;
                frame.add_WebMessageReceived(&message, &mut 0)
            }
        }));
        let downloads = DownloadStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let changed = download.clone();
            let changed = StateChangedEventHandler::create(Box::new(move |_, _| {
                changed(PageEvent::DownloadChanged);
                Ok(())
            }));
            unsafe {
                let started = args.DownloadOperation()?;
                started.add_StateChanged(&changed, &mut 0)?;
                download(if rules.ask.get() {
                    let waits = args.GetDeferral()?;
                    PageEvent::Save(Save { args, waits })
                } else {
                    PageEvent::Download(Download(started))
                });
            }
            Ok(())
        }));
        let history = HistoryChangedEventHandler::create(Box::new(move |_, _| {
            history(PageEvent::History);
            Ok(())
        }));
        let keys = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let (mut kind, mut key, mut status) = Default::default();
            unsafe {
                args.KeyEventKind(&mut kind)?;
                args.VirtualKey(&mut key)?;
                args.PhysicalKeyStatus(&mut status)?;
            }
            let down = kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN;
            if down && on_key(key, status.WasKeyDown.as_bool()) {
                unsafe { args.SetHandled(true)? };
            }
            Ok(())
        }));
        let (webview, controller) = (page.webview(), page.controller());
        // Older versions of the engine cannot do this, and then `find` says so.
        if let Ok(webview) = webview.cast::<ICoreWebView2_28>() {
            let report = Rc::new(move |find: Option<ICoreWebView2Find>| {
                let (mut at, mut count) = (0, 0);
                if let Some(find) = find {
                    unsafe {
                        find.ActiveMatchIndex(&mut at)?;
                        find.MatchCount(&mut count)?;
                    }
                }
                found(PageEvent::Found(at.max(0), count.max(0)));
                Ok(())
            });
            let again = report.clone();
            let at = FindActiveMatchIndexChangedEventHandler::create(Box::new(move |find, _| {
                report(find)
            }));
            let count =
                FindMatchCountChangedEventHandler::create(Box::new(move |find, _| again(find)));
            unsafe {
                webview.Find().and_then(|find| {
                    find.add_ActiveMatchIndexChanged(&at, &mut 0)?;
                    find.add_MatchCountChanged(&count, &mut 0)
                })
            }
            .map_err(webview2_com::Error::from)?;
        }
        // These only come after `ask_to_close`.
        let about_leaving = Rc::new(Cell::new(false));
        let was_about_leaving = about_leaving.clone();
        let opening =
            DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                let mut dialog = PWSTR::null();
                unsafe { args.ok_or(E_POINTER)?.ParameterObjectAsJson(&mut dialog)? };
                about_leaving.set(member(&take_pwstr(dialog), "type") == "beforeunload");
                unsaved(PageEvent::Unsaved);
                Ok(())
            }));
        let answered =
            DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |webview, args| {
                let (Some(webview), Some(args)) = (webview, args) else {
                    return Ok(());
                };
                // The page showed a message of its own first, and is still to be asked.
                if !was_about_leaving.get() {
                    return Ok(());
                }
                let mut answer = PWSTR::null();
                unsafe { args.ParameterObjectAsJson(&mut answer)? };
                if member(&take_pwstr(answer), "result") == "false" {
                    stay(PageEvent::MayClose(false));
                }
                devtools(&webview, "", "Page.disable", "{}", |_| Ok(()))
            }));
        unsafe {
            for (event, handler) in [
                (w!("Page.javascriptDialogOpening"), &opening),
                (w!("Page.javascriptDialogClosed"), &answered),
            ] {
                webview
                    .GetDevToolsProtocolEventReceiver(event)
                    .and_then(|event| event.add_DevToolsProtocolEventReceived(handler, &mut 0))
                    .map_err(webview2_com::Error::from)?;
            }
            webview
                .add_SourceChanged(&address, &mut 0)
                .and_then(|()| webview.add_HistoryChanged(&history, &mut 0))
                .and_then(|()| webview.add_NewWindowRequested(&new_window, &mut 0))
                .and_then(|()| webview.add_ProcessFailed(&process, &mut 0))
                .and_then(|()| webview.add_PermissionRequested(&permissions, &mut 0))
                .and_then(|()| {
                    webview
                        .cast::<ICoreWebView2_14>()?
                        .add_ServerCertificateErrorDetected(&certificate, &mut 0)
                })
                .and_then(|()| webview.add_WebResourceRequested(&requested, &mut 0))
                .and_then(|()| {
                    let webview = webview.cast::<ICoreWebView2_22>()?;
                    [w!("http*"), w!("rust-browser:*")]
                        .into_iter()
                        .try_for_each(|url| {
                            webview.AddWebResourceRequestedFilterWithRequestSourceKinds(
                                url,
                                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
                            )
                        })
                })
                .and_then(|()| webview.add_NavigationStarting(&starting, &mut 0))
                .and_then(|()| webview.add_ContentLoading(&content, &mut 0))
                .and_then(|()| webview.add_NavigationCompleted(&completed, &mut 0))
                .and_then(|()| webview.add_WebMessageReceived(&message, &mut 0))
                .and_then(|()| webview.cast::<ICoreWebView2_15>())
                .and_then(|webview| {
                    webview.add_DOMContentLoaded(&ready, &mut 0)?;
                    webview.add_FrameCreated(&frames, &mut 0)?;
                    webview.add_DownloadStarting(&downloads, &mut 0)?;
                    webview.add_FaviconChanged(&icon_changed, &mut 0)
                })
                .and_then(|()| controller.add_AcceleratorKeyPressed(&keys, &mut 0))
        }
        .map_err(webview2_com::Error::from)?;
        Ok(Self(page))
    }

    pub fn load(&self, url: &str) -> Result<()> {
        self.0.load_url(url)
    }

    pub fn back(&self) -> Result<()> {
        Ok(unsafe { self.0.webview().GoBack() }.map_err(webview2_com::Error::from)?)
    }

    pub fn forward(&self) -> Result<()> {
        Ok(unsafe { self.0.webview().GoForward() }.map_err(webview2_com::Error::from)?)
    }

    pub fn reload(&self) -> Result<()> {
        self.0.reload()
    }

    pub fn stop(&self) -> Result<()> {
        Ok(unsafe { self.0.webview().Stop() }.map_err(webview2_com::Error::from)?)
    }

    /// Lets the page ask the user about unsaved work, as it does before it closes, but leaves it open.
    /// Reports the answer with [`PageEvent::MayClose`].
    pub fn ask_to_close(&self) -> windows::core::Result<()> {
        let webview = self.0.webview();
        // It would answer nothing while it sleeps.
        unsafe { webview.cast::<ICoreWebView2_3>()?.Resume()? };
        let page = webview.clone();
        devtools(&webview, "", "Page.enable", "{}", move |_| unsafe {
            page.Navigate(&HSTRING::from(MAY_CLOSE))
        })
    }

    pub fn url(&self) -> Result<String> {
        self.0.url()
    }

    /// Whether back and forward are possible.
    pub fn history(&self) -> Result<(bool, bool)> {
        let webview = self.0.webview();
        let (mut back, mut forward) = Default::default();
        unsafe {
            webview
                .CanGoBack(&mut back)
                .and_then(|()| webview.CanGoForward(&mut forward))
        }
        .map_err(webview2_com::Error::from)?;
        Ok((back.as_bool(), forward.as_bool()))
    }

    pub fn set_bounds(&self, bounds: Rect) -> Result<()> {
        self.0.set_bounds(bounds)
    }

    /// The color where the page draws nothing. `None` for white, which sites count on.
    pub fn set_background(&self, color: Option<u32>) -> Result<()> {
        let [_, r, g, b] = color.unwrap_or(0xFFFFFF).to_be_bytes();
        self.0.set_background_color((r, g, b, 255))
    }

    /// Calls `done` once the page has drawn what it is now. The page must not be hidden.
    pub fn painted(&self, done: impl FnOnce(PageEvent) + 'static) -> windows::core::Result<()> {
        // The second frame starts when the first one is done.
        const TWO_FRAMES: &str = r#"{"expression":"new Promise(done => requestAnimationFrame(() => requestAnimationFrame(done)))","awaitPromise":true}"#;
        let webview = self.0.webview();
        devtools(&webview, "", "Runtime.evaluate", TWO_FRAMES, |_| {
            done(PageEvent::Painted);
            Ok(())
        })
    }

    pub fn set_visible(&self, visible: bool) -> Result<()> {
        if visible {
            let webview = self.0.webview().cast::<ICoreWebView2_19>();
            webview
                .and_then(|webview| unsafe {
                    webview.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL)
                })
                .map_err(webview2_com::Error::from)?;
        }
        self.0.set_visible(visible)
    }

    /// Stops the scripts of a hidden page and lets Windows take its memory, until it is shown again.
    /// Does nothing while the page plays sound, and the engine may also refuse.
    pub fn suspend(&self, suspended: impl FnOnce() + 'static) -> Result<()> {
        let done = TrySuspendCompletedHandler::create(Box::new(move |_, done| {
            if done {
                suspended();
            }
            Ok(())
        }));
        let mut sound = Default::default();
        let webview = self.0.webview().cast::<ICoreWebView2_8>();
        Ok(webview
            .and_then(|webview| unsafe {
                webview.IsDocumentPlayingAudio(&mut sound)?;
                if sound.as_bool() {
                    return Ok(());
                }
                webview
                    .cast::<ICoreWebView2_19>()?
                    .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)?;
                webview.TrySuspend(&done)
            })
            .map_err(webview2_com::Error::from)?)
    }

    pub fn engine(&self) -> Engine {
        Engine(self.0.environment())
    }

    fn profile(&self) -> windows::core::Result<ICoreWebView2Profile> {
        unsafe { self.0.webview().cast::<ICoreWebView2_13>()?.Profile() }
    }

    /// Sets the theme, of which sites only learn whether it is light or dark, and how much of trackers is blocked,
    /// "off", "basic", "balanced" or "strict", for all pages.
    /// `autofill` says whether what is typed in forms is remembered.
    pub fn set_preferences(
        &self,
        theme: &str,
        tracking: &str,
        autofill: bool,
    ) -> windows::core::Result<()> {
        let profile = self.profile()?;
        unsafe {
            profile
                .cast::<ICoreWebView2Profile6>()?
                .SetIsGeneralAutofillEnabled(autofill)?;
            profile.SetPreferredColorScheme(match is_dark(theme) {
                Some(false) => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                Some(true) => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
                None => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
            })?;
            profile
                .cast::<ICoreWebView2Profile3>()?
                .SetPreferredTrackingPreventionLevel(match tracking {
                    "off" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
                    "basic" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
                    "strict" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
                    _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
                })
        }
    }

    /// Reports the answers that are kept for sites.
    pub fn exceptions(&self, done: impl FnOnce(PageEvent) + 'static) -> windows::core::Result<()> {
        list_exceptions(&self.profile()?.cast()?, done)
    }

    /// Keeps an answer for a site, and reports all of them then.
    pub fn set_exception(
        &self,
        new: &Exception,
        done: impl FnOnce(PageEvent) + 'static,
    ) -> windows::core::Result<()> {
        let profile = self.profile()?.cast::<ICoreWebView2Profile4>()?;
        let kind = PERMISSIONS.iter().find(|(_, p)| *p == new.permission);
        let (kind, _) = kind.ok_or(E_POINTER)?;
        let state = match new.access {
            Access::Ask => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
            Access::Allow => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
            Access::Block => COREWEBVIEW2_PERMISSION_STATE_DENY,
        };
        let again = profile.clone();
        let set = SetPermissionStateCompletedHandler::create(Box::new(move |result| {
            result?;
            list_exceptions(&again, done)
        }));
        unsafe { profile.SetPermissionState(*kind, &HSTRING::from(&*new.site), state, &set) }
    }

    /// Loads the pop-up of an extension at `url`, which is about the page `about`. Reports how large it
    /// is and when it lost the keyboard.
    pub fn show_popup(
        &self,
        about: Option<&Page>,
        url: String,
        on_event: impl Fn(PageEvent) + Clone + 'static,
    ) -> windows::core::Result<()> {
        let (webview, controller) = (self.0.webview(), self.0.controller());
        let closed = on_event.clone();
        let closed = WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
            closed(PageEvent::Left);
            Ok(())
        }));
        let left = FocusChangedEventHandler::create(Box::new(move |controller, _| {
            let mut window = HWND::default();
            let inside = unsafe {
                controller.ok_or(E_POINTER)?.ParentWindow(&mut window)?;
                IsChild(window, GetFocus())
            };
            // The engine also says so while the keyboard moves into the page.
            if !inside.as_bool() {
                on_event(PageEvent::Left);
            }
            Ok(())
        }));
        unsafe {
            webview.add_WindowCloseRequested(&closed, &mut 0)?;
            controller.add_LostFocus(&left, &mut 0)?;
        }
        let popup = webview.clone();
        let show = move |window: i64| -> windows::core::Result<()> {
            let script = format!("({})({window}", include_str!("popup.js"));
            let origin = url.split('/').take(3).collect::<Vec<_>>().join("/");
            let first = HSTRING::from(format!("{origin}/manifest.json"));
            let (url, background) = (HSTRING::from(url), script.clone());
            let awake = WebMessageReceivedEventHandler::create(Box::new(move |webview, args| {
                let (Some(webview), Some(args)) = (webview, args) else {
                    return Ok(());
                };
                let message = text(&args)?;
                let own = message.strip_prefix("awake\n").map(str::parse::<i64>);
                let Some(Ok(own)) = own else { return Ok(()) };
                let script = format!("{background}, {own})");
                let (popup, url) = (webview.clone(), url.clone());
                in_background(webview, &origin, script, move || unsafe {
                    popup.Navigate(&url)
                })
            }));
            let added = popup.clone();
            let ready = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(
                move |result, _| {
                    result?;
                    unsafe { added.Navigate(&first) }
                },
            ));
            let script = HSTRING::from(script + ")");
            unsafe {
                popup.add_WebMessageReceived(&awake, &mut 0)?;
                popup.AddScriptToExecuteOnDocumentCreated(&script, &ready)
            }
        };
        let Some(about) = about else { return show(0) };
        let webview = about.0.webview();
        devtools(&webview, "", "Browser.getWindowForTarget", "{}", |answer| {
            // Without it, the pop-up is about itself.
            show(member(&answer, "windowId").parse().unwrap_or(0))
        })
    }

    /// Reports all extensions.
    pub fn extensions(&self, done: impl FnOnce(PageEvent) + 'static) -> windows::core::Result<()> {
        list_extensions(&self.profile()?.cast()?, |all| {
            done(PageEvent::Extensions(
                all.into_iter().map(|(_, e)| e).collect(),
            ));
        })
    }

    /// Adds the extension in `folder`, whose files must stay there, and reports it.
    pub fn add_extension(
        &self,
        folder: &Path,
        done: impl FnOnce(PageEvent) + 'static,
    ) -> windows::core::Result<()> {
        let profile = self.profile()?.cast::<ICoreWebView2Profile7>()?;
        let path = folder.to_path_buf();
        let added =
            ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, new| {
                let new = result.and_then(|()| extension(&new.ok_or(E_POINTER)?));
                done(PageEvent::ExtensionAdded(path, new));
                Ok(())
            }));
        unsafe { profile.AddBrowserExtension(&HSTRING::from(folder), &added) }
    }

    /// Turns an extension on or off, or removes it for `None`, and reports that.
    pub fn change_extension(
        &self,
        id: String,
        on: Option<bool>,
        done: impl FnOnce(PageEvent) + 'static,
    ) -> windows::core::Result<()> {
        list_extensions(&self.profile()?.cast()?, move |all| {
            let Some((found, _)) = all.into_iter().find(|(_, e)| e.id == id) else {
                return done(PageEvent::ExtensionChanged(id, Ok(true)));
            };
            // Only one of the two handlers runs, or none if the engine refuses at once.
            let done = Rc::new(Cell::new(Some(done)));
            let again = done.clone();
            let name = id.clone();
            let changed = move |result: windows::core::Result<()>| {
                if let Some(done) = again.take() {
                    done(PageEvent::ExtensionChanged(
                        name,
                        result.map(|()| on.is_none()),
                    ));
                }
                Ok(())
            };
            let started = unsafe {
                match on {
                    Some(on) => {
                        let handler =
                            BrowserExtensionEnableCompletedHandler::create(Box::new(changed));
                        found.Enable(on, &handler)
                    }
                    None => {
                        let handler =
                            BrowserExtensionRemoveCompletedHandler::create(Box::new(changed));
                        found.Remove(&handler)
                    }
                }
            };
            if let Err(error) = started
                && let Some(done) = done.take()
            {
                done(PageEvent::ExtensionChanged(id, Err(error)));
            }
        })
    }

    /// Deletes the cookies and all else that the site of this page has saved, and loads the page
    /// again.
    pub fn forget_site(&self) -> Result<()> {
        let url = self.url()?;
        let Some(site) = crate::permission::site(&url) else {
            return Ok(());
        };
        let webview = self.0.webview();
        let forget = || -> windows::core::Result<()> {
            let cookies = unsafe { webview.cast::<ICoreWebView2_2>()?.CookieManager()? };
            let (page, manager) = (webview.clone(), cookies.clone());
            // Also those that belong to the site above it, such as example.com for www.example.com.
            let listed = GetCookiesCompletedHandler::create(Box::new(move |result, list| {
                result?;
                let list = list.ok_or(E_POINTER)?;
                let mut count = 0;
                unsafe {
                    list.Count(&mut count)?;
                    for i in 0..count {
                        manager.DeleteCookie(&list.GetValueAtIndex(i)?)?;
                    }
                }
                let again = page.clone();
                let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                    move |result, _| {
                        result?;
                        unsafe { again.Reload() }
                    },
                ));
                // The address of a site has no characters that JSON would need to escape.
                let what = format!(r#"{{"origin":"{site}","storageTypes":"all"}}"#);
                let what = HSTRING::from(what);
                unsafe {
                    page.CallDevToolsProtocolMethod(w!("Storage.clearDataForOrigin"), &what, &done)
                }
            }));
            unsafe { cookies.GetCookies(&HSTRING::from(&*url), &listed) }
        };
        Ok(forget().map_err(webview2_com::Error::from)?)
    }

    /// Where downloads of all pages go.
    pub fn download_folder(&self) -> windows::core::Result<String> {
        let mut folder = PWSTR::null();
        unsafe { self.profile()?.DefaultDownloadFolderPath(&mut folder)? };
        Ok(take_pwstr(folder))
    }

    pub fn set_download_folder(&self, folder: &str) -> windows::core::Result<()> {
        let folder = HSTRING::from(folder);
        unsafe { self.profile()?.SetDefaultDownloadFolderPath(&folder) }
    }

    /// Clears what the engine itself keeps, for all pages, from this time on in seconds since 1970.
    pub fn clear(&self, kind: Kind, since: i64) -> windows::core::Result<()> {
        let done = ClearBrowsingDataCompletedHandler::create(Box::new(|result| {
            result.inspect_err(|error| eprintln!("{error}"))
        }));
        let kind = match kind {
            Kind::History => COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY,
            Kind::Cache => COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
            Kind::Sites => COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE,
            Kind::Forms => COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL,
        };
        let profile = self.profile()?.cast::<ICoreWebView2Profile2>()?;
        unsafe { profile.ClearBrowsingDataInTimeRange(kind, since as f64, u32::MAX.into(), &done) }
    }

    /// Highlights `text` in the page and goes to the first match. Ends that for an empty text.
    pub fn find(&self, text: &str) -> Result<()> {
        let started = FindStartCompletedHandler::create(Box::new(|_| Ok(())));
        let webview = self.0.webview().cast::<ICoreWebView2_28>();
        Ok(webview
            .and_then(|webview| unsafe {
                let find = webview.Find()?;
                find.Stop()?;
                if text.is_empty() {
                    return Ok(());
                }
                let environment = self.0.environment().cast::<ICoreWebView2Environment15>()?;
                let options = environment.CreateFindOptions()?;
                options.SetFindTerm(&HSTRING::from(text))?;
                options.SetShouldHighlightAllMatches(true)?;
                options.SetSuppressDefaultFindDialog(true)?;
                find.Start(&options, &started)
            })
            .map_err(webview2_com::Error::from)?)
    }

    pub fn find_next(&self, forward: bool) -> Result<()> {
        let webview = self.0.webview().cast::<ICoreWebView2_28>();
        Ok(webview
            .and_then(|webview| unsafe {
                let find = webview.Find()?;
                if forward {
                    find.FindNext()
                } else {
                    find.FindPrevious()
                }
            })
            .map_err(webview2_com::Error::from)?)
    }

    /// Zooms in or out by `steps`, or to `normal` for 0. Returns the new factor.
    pub fn zoom(&self, steps: i32, normal: f64) -> Result<f64> {
        let controller = self.0.controller();
        let mut now = 1.0;
        unsafe { controller.ZoomFactor(&mut now) }.map_err(webview2_com::Error::from)?;
        let to = zoomed(now, steps, normal);
        unsafe { controller.SetZoomFactor(to) }.map_err(webview2_com::Error::from)?;
        Ok(to)
    }

    pub fn set_muted(&self, muted: bool) -> Result<()> {
        let webview = self.0.webview().cast::<ICoreWebView2_8>();
        Ok(webview
            .and_then(|webview| unsafe { webview.SetIsMuted(muted) })
            .map_err(webview2_com::Error::from)?)
    }

    /// Takes a picture of the page as it is now, scaled to `width` and cut off below `height`. Calls
    /// `done` later, unless that fails. The page must not be hidden before.
    // shortcut: does not notice password fields in frames of other sites, whose text is dots anyway
    pub fn capture(
        &self,
        [width, height]: [u32; 2],
        done: impl FnOnce(PageEvent) + 'static,
    ) -> Result<()> {
        const ASKS_FOR_PASSWORD: PCWSTR = w!("!!document.querySelector('input[type=password]')");
        let webview = self.0.webview();
        let url = self.url()?;
        let take = || -> windows::core::Result<()> {
            let stream = unsafe { SHCreateMemStream(None) }.ok_or(E_POINTER)?;
            let (page, picture) = (webview.clone(), stream.clone());
            let captured = CapturePreviewCompletedHandler::create(Box::new(move |result| {
                result?;
                let checked = ExecuteScriptCompletedHandler::create(Box::new(move |_, secret| {
                    // Anything else than a clear no counts as a yes.
                    let pixels = match secret.as_str() {
                        "false" => {
                            unsafe { picture.Seek(0, STREAM_SEEK_SET, None)? };
                            Some(decode(&picture, width, height)?)
                        }
                        _ => None,
                    };
                    done(PageEvent::Captured(url, pixels));
                    Ok(())
                }));
                unsafe { page.ExecuteScript(ASKS_FOR_PASSWORD, &checked) }
            }));
            let format = COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG;
            unsafe { webview.CapturePreview(format, &stream, &captured) }
        };
        Ok(take().map_err(webview2_com::Error::from)?)
    }

    /// Takes a picture of the page to blur behind a menu, as [`Page::capture`] does. It may show
    /// anything, so it must not be kept once the menu is closed. Calls `done` in another thread, as a
    /// picture this large takes a while to read. If that fails, the menu stays solid.
    pub fn look_behind(
        &self,
        [width, height]: [u32; 2],
        done: impl FnOnce(Pixels) + Send + 'static,
    ) -> windows::core::Result<()> {
        let stream = unsafe { SHCreateMemStream(None) }.ok_or(E_POINTER)?;
        let picture = stream.clone();
        let captured = CapturePreviewCompletedHandler::create(Box::new(move |result| {
            result?;
            let bytes = read(&picture)?;
            thread::spawn(move || {
                if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
                    return;
                }
                let picture = unsafe { SHCreateMemStream(Some(&bytes)) };
                let pixels = picture.map(|picture| decode(&picture, width, height));
                unsafe { CoUninitialize() };
                if let Some(Ok(pixels)) = pixels {
                    done(pixels);
                }
            });
            Ok(())
        }));
        let format = COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG;
        unsafe { self.0.webview().CapturePreview(format, &stream, &captured) }
    }

    /// Reports the menus that the page asks for from now on, in place of showing them.
    pub fn hand_over_menu(
        &self,
        on_event: impl Fn(PageEvent) + 'static,
    ) -> windows::core::Result<()> {
        let asked = ContextMenuRequestedEventHandler::create(Box::new(move |webview, args| {
            let (Some(webview), Some(args)) = (webview, args) else {
                return Ok(());
            };
            let mut rows = page_rows(&unsafe { args.MenuItems()? })?;
            // The engine does not tell its suggestions for a misspelled word, only their rows.
            let mut words = Vec::new();
            if rows.iter().any(PageRow::is_untold) {
                let mut word = PWSTR::null();
                unsafe { args.ContextMenuTarget()?.SelectionText(&mut word)? };
                let mut found = spellings(&take_pwstr(word)).unwrap_or_default().into_iter();
                for row in rows.iter_mut().filter(|row| row.is_untold()) {
                    if let Some(word) = found.next() {
                        words.push((row.id, word.clone()));
                        row.label = word;
                    }
                }
                rows.retain(|row| !row.is_untold());
                if words.is_empty() {
                    // Its own menu shows them.
                    return Ok(());
                }
            }
            if rows.is_empty() {
                return Ok(());
            }
            let mut at = Default::default();
            let waits = unsafe {
                args.Location(&mut at)?;
                args.SetHandled(true)?;
                args.GetDeferral()?
            };
            on_event(PageEvent::Menu(PageMenu {
                args,
                waits,
                webview,
                words,
                rows,
                at: [at.x, at.y],
            }));
            Ok(())
        }));
        let webview = self.0.webview().cast::<ICoreWebView2_11>()?;
        unsafe { webview.add_ContextMenuRequested(&asked, &mut 0) }
    }

    /// Fills in a site, name and password, if the page still belongs to that site.
    pub fn fill(&self, login: [&str; 3]) -> Result<()> {
        let script = format!("({LOGIN})([{}])", login.map(quote).join(","));
        let done = ExecuteScriptCompletedHandler::create(Box::new(|result, _| result));
        let webview = self.0.webview();
        unsafe { webview.ExecuteScript(&HSTRING::from(script), &done) }
            .map_err(webview2_com::Error::from)?;
        Ok(())
    }

    /// Reports whether the page shows a password field.
    pub fn asks_for_password(&self, done: impl FnOnce(PageEvent) + 'static) -> Result<()> {
        let script = w!(
            "[...document.querySelectorAll('input[type=password]')].some(e => e.checkVisibility())"
        );
        let ran = ExecuteScriptCompletedHandler::create(Box::new(move |_, answer| {
            done(PageEvent::AsksForPassword(answer != "false"));
            Ok(())
        }));
        let webview = self.0.webview();
        unsafe { webview.ExecuteScript(script, &ran) }.map_err(webview2_com::Error::from)?;
        Ok(())
    }

    /// Shows this page of the browser, or the reader view on a site, in another theme. Leaves all else
    /// of a site alone.
    pub fn show_theme(&self, theme: &str) -> windows::core::Result<()> {
        let script = format!(
            "{{ const shown = location.href.startsWith({}) ? document.documentElement \
             : document.querySelector('rust-browser-reader'); \
             if (shown) shown.dataset.theme = {}; }}",
            quote(HOME),
            quote(theme),
        );
        let done = ExecuteScriptCompletedHandler::create(Box::new(|_, _| Ok(())));
        unsafe {
            self.0
                .webview()
                .ExecuteScript(&HSTRING::from(script), &done)
        }
    }

    /// Opens or closes the reader view if `toggle` is set, and reports how it is then.
    pub fn reader(
        &self,
        toggle: bool,
        theme: &str,
        done: impl FnOnce(PageEvent) + 'static,
    ) -> Result<()> {
        let theme = quote(theme);
        let script = format!("({})({toggle},{theme})", include_str!("pages/reader.js"));
        let ran = ExecuteScriptCompletedHandler::create(Box::new(move |_, state| {
            done(PageEvent::Reader(match state.as_str() {
                r#""open""# => Some(true),
                r#""closed""# => Some(false),
                _ => None,
            }));
            Ok(())
        }));
        let webview = self.0.webview();
        unsafe { webview.ExecuteScript(&HSTRING::from(script), &ran) }
            .map_err(webview2_com::Error::from)?;
        Ok(())
    }

    /// Opens the print preview.
    pub fn print(&self) -> Result<()> {
        let webview = self.0.webview().cast::<ICoreWebView2_16>();
        Ok(webview
            .and_then(|webview| unsafe {
                webview.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)
            })
            .map_err(webview2_com::Error::from)?)
    }

    /// Asks where to save the page.
    pub fn save(&self) -> Result<()> {
        let done = ShowSaveAsUICompletedHandler::create(Box::new(|_, _| Ok(())));
        let webview = self.0.webview().cast::<ICoreWebView2_25>();
        Ok(webview
            .and_then(|webview| unsafe { webview.ShowSaveAsUI(&done) })
            .map_err(webview2_com::Error::from)?)
    }

    pub fn developer_tools(&self) -> Result<()> {
        Ok(unsafe { self.0.webview().OpenDevToolsWindow() }.map_err(webview2_com::Error::from)?)
    }

    /// Lets the window show through the page in these areas, with the radius of their corners. The
    /// page keeps its layout.
    pub fn set_holes(&self, holes: &[([i32; 4], i32)]) -> Result<()> {
        let mut container = HWND::default();
        unsafe { self.0.controller().ParentWindow(&mut container) }
            .map_err(webview2_com::Error::from)?;
        // SAFETY: Windows owns the first region afterwards, the others are deleted here.
        unsafe {
            let region = (!holes.is_empty()).then(|| {
                // Large enough for any page. The right and bottom edges are not part of a region.
                let all = CreateRectRgn(0, 0, 32767, 32767);
                for ([left, top, right, bottom], radius) in holes {
                    let (right, bottom, round) = (right + 1, bottom + 1, 2 * radius);
                    let hole = CreateRoundRectRgn(*left, *top, right, bottom, round, round);
                    CombineRgn(Some(all), Some(all), Some(hole), RGN_DIFF);
                    let _ = DeleteObject(hole.into());
                }
                all
            });
            SetWindowRgn(container, region, true);
        }
        Ok(())
    }

    /// Gives the page the keyboard.
    pub fn focus(&self) -> Result<()> {
        self.0.focus()
    }

    /// Gives the window around the page, and so the toolbar, the keyboard.
    pub fn focus_window(&self) -> Result<()> {
        self.0.focus_parent()
    }
}

#[cfg(test)]
mod tests {
    use super::{member, zoomed};

    #[test]
    fn reads_members() {
        let json = r#"{"sessionId":"A1","bounds":{"windowId":7}}"#;
        assert_eq!(member(json, "sessionId"), "A1");
        assert_eq!(member(json, "windowId"), "7");
        assert_eq!(member(json, "other"), "");
        assert_eq!(member("", "other"), "");
    }

    #[test]
    fn zoom_steps() {
        assert_eq!(zoomed(1.0, 1, 1.0), 1.1);
        assert_eq!(zoomed(1.1000001, -1, 1.0), 1.0);
        assert_eq!(zoomed(5.0, 1, 1.0), 5.0);
        assert_eq!(zoomed(0.25, -1, 1.0), 0.25);
        assert_eq!(zoomed(1.75, 0, 1.25), 1.25);
    }
}
