//! Brings the app behind an activity to the front.

use windows::core::{Result, BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// `id` is an app id, or an executable name for classic programs.
pub fn focus(id: &str) {
    let exe = id.rsplit(['\\', '/']).next().unwrap_or(id).to_lowercase();
    let mut find = Find { stem: exe.trim_end_matches(".exe").into(), found: None };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut find as *mut _ as isize));
        if let Some(window) = find.found {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        } else {
            let _ = activate(id);
        }
    }
}

/// Brings up the first visible window owned by one of `pids`, in order.
pub fn focus_process(pids: &[u32]) {
    let mut find = Owned { pids, best: None };
    unsafe {
        let _ = EnumWindows(Some(visit_owned), LPARAM(&mut find as *mut _ as isize));
        if let Some((_, window)) = find.best {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        }
    }
}

/// True when the window in front belongs to one of `pids`.
pub fn in_front(pids: &[u32]) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pids.contains(&pid)
}

struct Owned<'a> {
    pids: &'a [u32],
    best: Option<(usize, HWND)>,
}

unsafe extern "system" fn visit_owned(window: HWND, l: LPARAM) -> BOOL {
    unsafe {
        let find = &mut *(l.0 as *mut Owned);
        if IsWindowVisible(window).as_bool() && GetWindowTextLengthW(window) > 0 {
            let mut pid = 0;
            GetWindowThreadProcessId(window, Some(&mut pid));
            if let Some(rank) = find.pids.iter().position(|p| *p == pid) {
                if find.best.is_none_or(|b| rank < b.0) {
                    find.best = Some((rank, window));
                }
            }
        }
    }
    true.into()
}

unsafe fn activate(id: &str) -> Result<()> {
    unsafe {
        let shell: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
        shell.ActivateApplication(&HSTRING::from(id), None, AO_NONE)?;
    }
    Ok(())
}

struct Find {
    stem: String,
    found: Option<HWND>,
}

unsafe extern "system" fn visit(window: HWND, l: LPARAM) -> BOOL {
    unsafe {
        let find = &mut *(l.0 as *mut Find);
        if !IsWindowVisible(window).as_bool() || GetWindowTextLengthW(window) == 0 {
            return true.into();
        }
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return true.into();
        };
        let mut path = [0u16; 512];
        let mut len = path.len() as u32;
        let named = QueryFullProcessImageNameW(
            process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len,
        );
        let _ = CloseHandle(process);
        if named.is_ok() {
            let path = String::from_utf16_lossy(&path[..len as usize]).to_lowercase();
            let stem = path.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe");
            if stem == find.stem {
                find.found = Some(window);
                return false.into();
            }
        }
    }
    true.into()
}
