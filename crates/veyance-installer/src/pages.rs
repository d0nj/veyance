use std::path::Path;
use std::sync::{Arc, Mutex};

use windows_sys::Win32::Foundation::{HWND, LPARAM, S_FALSE, S_OK, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TD_ERROR_ICON, TDCBF_CANCEL_BUTTON, TDCBF_CLOSE_BUTTON,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_CALLBACK_TIMER, TDF_SHOW_MARQUEE_PROGRESS_BAR,
    TDF_VERIFICATION_FLAG_CHECKED, TDM_ENABLE_BUTTON, TDM_NAVIGATE_PAGE,
    TDM_SET_PROGRESS_BAR_MARQUEE, TDN_BUTTON_CLICKED, TDN_NAVIGATED, TDN_TIMER,
    TDN_VERIFICATION_CLICKED, TaskDialogIndirect,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{IDCANCEL, SendMessageW};
use windows_sys::core::{BOOL, HRESULT, PCWSTR};

use veyance_win_install::{APP_NAME, EXE_NAME};

use crate::args::Args;
use crate::install;

const BTN_INSTALL: i32 = 100;
const BTN_CLOSE_AND_INSTALL: i32 = 101;
const BTN_FINISH: i32 = 102;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Welcome,
    Running,
    Installing,
    Done,
    Failed,
}

struct Page {
    config: TASKDIALOGCONFIG,
    _strings: Vec<Vec<u16>>,
    _buttons: Vec<TASKDIALOG_BUTTON>,
}

struct PageText<'a> {
    instruction: &'a str,
    content: &'a str,
    footer: &'a str,
    verification: &'a str,
}

fn build_page(
    text: PageText<'_>,
    buttons: &[(i32, &str)],
    common_buttons: i32,
    flags: i32,
    error: bool,
) -> Page {
    let mut strings = Vec::with_capacity(5 + buttons.len());
    let mut keep = |s: &str| -> PCWSTR {
        if s.is_empty() {
            return std::ptr::null();
        }
        let mut wide = Vec::with_capacity(s.len() + 1);
        wide.extend(s.encode_utf16());
        wide.push(0);
        let ptr = wide.as_ptr();
        strings.push(wide);
        ptr
    };

    let title = keep(&format!("{APP_NAME} Setup"));
    let instruction = keep(text.instruction);
    let content = keep(text.content);
    let footer = keep(text.footer);
    let verification = keep(text.verification);
    let td_buttons: Vec<TASKDIALOG_BUTTON> = buttons
        .iter()
        .map(|&(id, label)| TASKDIALOG_BUTTON {
            nButtonID: id,
            pszButtonText: keep(label),
        })
        .collect();

    let mut config: TASKDIALOGCONFIG = unsafe { std::mem::zeroed() };
    config.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
    config.hInstance = unsafe { GetModuleHandleW(std::ptr::null()) };
    config.dwFlags = flags;
    config.dwCommonButtons = common_buttons;
    config.pszWindowTitle = title;
    config.Anonymous1.pszMainIcon = if error {
        TD_ERROR_ICON
    } else {
        std::ptr::without_provenance(1)
    };
    config.pszMainInstruction = instruction;
    config.pszContent = content;
    config.pszFooter = footer;
    config.pszVerificationText = verification;
    config.cButtons = td_buttons.len() as u32;
    config.pButtons = td_buttons.as_ptr();
    config.nDefaultButton = td_buttons.first().map_or(0, |b| b.nButtonID);
    config.pfCallback = Some(callback);

    Page {
        config,
        _strings: strings,
        _buttons: td_buttons,
    }
}

struct Wizard<'a> {
    root: &'a Path,
    args: &'a Args,
    stage: Stage,
    desktop: bool,
    launch: bool,
    result: Arc<Mutex<Option<Result<(), String>>>>,
    pages: Vec<(Stage, Page)>,
}

impl Wizard<'_> {
    fn navigate(&mut self, hwnd: HWND, stage: Stage) {
        self.stage = stage;
        let me = (self as *mut Wizard<'_>) as isize;
        let Some((_, page)) = self.pages.iter_mut().find(|(s, _)| *s == stage) else {
            return;
        };
        page.config.lpCallbackData = me;
        unsafe {
            SendMessageW(
                hwnd,
                TDM_NAVIGATE_PAGE as u32,
                0,
                (&page.config as *const TASKDIALOGCONFIG) as LPARAM,
            );
        }
    }

    fn start_install(&self) {
        let root = self.root.to_path_buf();
        let desktop = self.desktop;
        let args = self.args.clone();
        let result = self.result.clone();
        std::thread::spawn(move || {
            let outcome = install::perform_install(&root, desktop, &args);
            if let Err(err) = &outcome {
                args.log(&format!("install failed: {err}"));
            }
            *result.lock().unwrap_or_else(|e| e.into_inner()) = Some(outcome);
        });
    }

    fn set_failed(&mut self, error: &str) {
        let failed = build_page(
            PageText {
                instruction: &format!("Couldn't install {APP_NAME}"),
                content: error,
                footer: "",
                verification: "",
            },
            &[],
            TDCBF_CLOSE_BUTTON,
            TDF_ALLOW_DIALOG_CANCELLATION,
            true,
        );
        self.pages.retain(|(s, _)| *s != Stage::Failed);
        self.pages.push((Stage::Failed, failed));
    }
}

unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    _lparam: LPARAM,
    data: isize,
) -> HRESULT {
    if data == 0 {
        return S_OK;
    }
    let wizard = unsafe { &mut *(data as *mut Wizard<'_>) };
    match msg as i32 {
        TDN_VERIFICATION_CLICKED => match wizard.stage {
            Stage::Welcome => wizard.desktop = wparam != 0,
            Stage::Done => wizard.launch = wparam != 0,
            _ => {}
        },
        TDN_BUTTON_CLICKED => match (wizard.stage, wparam as i32) {
            (Stage::Welcome, BTN_INSTALL) => {
                let next = if veyance_win_install::is_app_running(wizard.root) {
                    Stage::Running
                } else {
                    Stage::Installing
                };
                wizard.navigate(hwnd, next);
                return S_FALSE;
            }
            (Stage::Running, BTN_CLOSE_AND_INSTALL) => {
                wizard.navigate(hwnd, Stage::Installing);
                return S_FALSE;
            }
            (Stage::Installing, _) => return S_FALSE,
            _ => {}
        },
        TDN_NAVIGATED if wizard.stage == Stage::Installing => {
            unsafe {
                SendMessageW(hwnd, TDM_SET_PROGRESS_BAR_MARQUEE as u32, 1, 0);
                SendMessageW(hwnd, TDM_ENABLE_BUTTON as u32, IDCANCEL as WPARAM, 0);
            }
            wizard.start_install();
        }
        TDN_TIMER if wizard.stage == Stage::Installing => {
            let outcome = wizard
                .result
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            match outcome {
                Some(Ok(())) => {
                    wizard.launch = true;
                    let exe = wizard.root.join(EXE_NAME);
                    std::thread::spawn(move || {
                        let _ = veyance_win_install::prewarm_first_start(&exe);
                    });
                    wizard.navigate(hwnd, Stage::Done);
                }
                Some(Err(err)) => {
                    wizard.set_failed(&err);
                    wizard.navigate(hwnd, Stage::Failed);
                }
                None => {}
            }
        }
        _ => {}
    }
    S_OK
}

pub fn run(root: &Path, args: &Args) -> i32 {
    let version = env!("CARGO_PKG_VERSION");
    let footer = format!("Installs in {}", root.display());

    let welcome = build_page(
        PageText {
            instruction: &format!("Install {APP_NAME}"),
            content: &format!(
                "Version {version}, for your Windows account only. No administrator rights needed."
            ),
            footer: &footer,
            verification: "Create a desktop shortcut",
        },
        &[(BTN_INSTALL, "Install")],
        TDCBF_CANCEL_BUTTON,
        TDF_ALLOW_DIALOG_CANCELLATION | TDF_VERIFICATION_FLAG_CHECKED,
        false,
    );
    let running = build_page(
        PageText {
            instruction: &format!("{APP_NAME} is running"),
            content: "Setup will close it to install this version.",
            footer: "",
            verification: "",
        },
        &[(BTN_CLOSE_AND_INSTALL, "Close and install")],
        TDCBF_CANCEL_BUTTON,
        TDF_ALLOW_DIALOG_CANCELLATION,
        false,
    );
    let installing = build_page(
        PageText {
            instruction: &format!("Installing {APP_NAME}..."),
            content: "This takes a few seconds.",
            footer: "",
            verification: "",
        },
        &[],
        TDCBF_CANCEL_BUTTON,
        TDF_SHOW_MARQUEE_PROGRESS_BAR | TDF_CALLBACK_TIMER,
        false,
    );
    let done = build_page(
        PageText {
            instruction: &format!("{APP_NAME} is installed"),
            content: "Find it in the Start menu.",
            footer: "",
            verification: &format!("Launch {APP_NAME}"),
        },
        &[(BTN_FINISH, "Finish")],
        0,
        TDF_ALLOW_DIALOG_CANCELLATION | TDF_VERIFICATION_FLAG_CHECKED,
        false,
    );

    let mut wizard = Wizard {
        root,
        args,
        stage: Stage::Welcome,
        desktop: true,
        launch: false,
        result: Arc::default(),
        pages: vec![
            (Stage::Welcome, welcome),
            (Stage::Running, running),
            (Stage::Installing, installing),
            (Stage::Done, done),
        ],
    };

    let me = (&mut wizard as *mut Wizard<'_>) as isize;
    let mut first = wizard.pages[0].1.config;
    first.lpCallbackData = me;
    let mut verified: BOOL = 0;
    unsafe {
        TaskDialogIndirect(
            &first,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut verified,
        );
    }

    match wizard.stage {
        Stage::Done if wizard.launch => install::launch(root, args),
        Stage::Done => 0,
        Stage::Failed => 1,
        _ => 2,
    }
}
