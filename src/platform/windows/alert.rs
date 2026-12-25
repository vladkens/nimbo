// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! System alerts on Windows ([crate::Alert]) as task dialogs: owned by the window that asked
//! ([crate::Alert::show]), its answer sent to the window, or by none, in front
//! ([crate::Main::alert]). `TaskDialogIndirect` runs the thread's messages until it closes, the
//! windows' frames coming from their modal timer meanwhile.
//!
//! It is comctl32 6's, which a process gets only through an activation context of a manifest
//! naming it; an app has none of its own, so the context is made from the manifest Windows keeps
//! in shell32.dll (resource 124, as WinForms' `EnableVisualStyles` does with its own) and active
//! while the dialog is made, and the function is looked up in the comctl32 it loads: imported,
//! the program wouldn't start (comctl32 5 has no task dialogs). The buttons are custom ones, the
//! Cancel one with `IDCANCEL`, so Escape and the close box choose it; with none, neither closes
//! the dialog. Windows has no destructive style: a destructive alert gets the warning icon.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, WPARAM};
use windows_sys::Win32::System::ApplicationInstallationAndServicing::{
  ACTCTXW, ActivateActCtx, CreateActCtxW, DeactivateActCtx,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::UI::Controls::{
  TASKDIALOG_BUTTON, TASKDIALOGCONFIG, TD_WARNING_ICON, TDF_ALLOW_DIALOG_CANCELLATION,
  TDF_POSITION_RELATIVE_TO_WINDOW, TDN_CREATED,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::WindowsAndMessaging::{
  GetWindowTextW, HWND_TOPMOST, IDCANCEL, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos,
};
use windows_sys::core::{BOOL, HRESULT};

use super::app::host;
use super::{WAITING, handles, modal, wide, with_window};
use crate::Alert;
use crate::app::Event;
use crate::diag::say;
use crate::menu::ButtonRole;
use crate::shell::OnAlert;
use crate::ui::Id;

/// `ACTCTX_FLAG_RESOURCE_NAME_VALID`: the manifest is a resource of the image `lpSource` names.
const RESOURCE_NAME_VALID: u32 = 0x8;
/// shell32.dll's manifest resource naming Common Controls 6.
const SHELL32_MANIFEST: usize = 124;
/// A custom button's id: its number past this one; the Cancel one is `IDCANCEL`.
const FIRST: i32 = 100;

/// `GetProcAddress`'s answer.
type Proc = unsafe extern "system" fn() -> isize;
type TaskDialogIndirect =
  unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;

thread_local! {
  /// The alerts windows asked for, waiting for the one up (one at a time: a second owned by the
  /// same window would enable it as it closed), or for their window to be enabled again (a file
  /// dialog over it).
  static ASKED: RefCell<VecDeque<(HWND, Id, Alert<usize>)>> = const { RefCell::new(VecDeque::new()) };
  /// A window's alert is up.
  static UP: Cell<bool> = const { Cell::new(false) };
}

/// Shows the alerts window `hwnd` asked for ([crate::Runtime::take_alerts]) and those waiting,
/// one after another, sending each answer to its window as [Event::Alert] (kept for it while it
/// is busy); whether it asked. Outside the window's borrow.
pub(super) fn apply(hwnd: HWND) -> bool {
  let asked = with_window(hwnd, |w| w.rt.take_alerts()).unwrap_or_default();
  let any = !asked.is_empty();
  ASKED.with_borrow_mut(|q| q.extend(asked.into_iter().map(|(on, a)| (hwnd, on, a))));
  if UP.replace(true) {
    return any;
  }

  while let Some((owner, on, a)) = next() {
    modal(1);
    let (button, suppressed) = run(owner, &a);
    modal(-1);
    let mut ev = Some(Event::Alert { on, button, suppressed });
    with_window(owner, |w| ev.take().map(|ev| w.send(ev)));
    if let Some(ev) = ev {
      WAITING.with_borrow_mut(|q| q.push((owner, ev)));
    }
  }

  UP.set(false);
  any
}

/// The first alert waiting whose window is enabled, those of windows gone dropped.
fn next() -> Option<(HWND, Id, Alert<usize>)> {
  ASKED.with_borrow_mut(|q| {
    let open = handles();
    q.retain(|(h, ..)| open.contains(h));
    let i = q.iter().position(|(h, ..)| unsafe { IsWindowEnabled(*h) } != 0)?;
    q.remove(i)
  })
}

/// Runs `a` owned by no window, in front, then `done` with its answer.
pub fn alert(a: Alert<usize>, done: OnAlert) {
  let (button, suppressed) = run(null_mut(), &a);
  done(button, suppressed);
}

/// Runs `a` owned by `owner` (none: in front of every window): the number of the button chosen,
/// `None` when it closed with none or couldn't show, and the check box.
fn run(owner: HWND, a: &Alert<usize>) -> (Option<usize>, bool) {
  let Some((ctx, show)) = comctl6() else {
    say!(Warn, "no task dialogs (comctl32 6): {}: {}", a.title, a.message);
    return (None, false);
  };

  // Return's first, the rest in the order given, the Cancel one last.
  let (cancel, default) = (a.cancel_button(), a.default_button());
  let order: Vec<usize> = a.primary().into_iter().chain(cancel).collect();
  let id = |i: usize| if Some(i) == cancel { IDCANCEL } else { FIRST + i as i32 };
  let labels: Vec<Vec<u16>> = order.iter().map(|&i| wide(&a.buttons[i].label)).collect();
  let buttons: Vec<TASKDIALOG_BUTTON> = (order.iter().zip(&labels))
    .map(|(&i, l)| TASKDIALOG_BUTTON { nButtonID: id(i), pszButtonText: l.as_ptr() })
    .collect();
  let (title, message) = (wide(&a.title), wide(&a.message));
  let check = a.suppression.as_deref().map(wide);
  let mut app = [0u16; 256];
  unsafe { GetWindowTextW(host(), app.as_mut_ptr(), app.len() as i32) };

  let mut c = TASKDIALOGCONFIG {
    cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
    hwndParent: owner,
    pszWindowTitle: app.as_ptr(),
    pszMainInstruction: title.as_ptr(),
    pszContent: if a.message.is_empty() { null() } else { message.as_ptr() },
    cButtons: buttons.len() as u32,
    pButtons: buttons.as_ptr(),
    nDefaultButton: default.map_or(0, id),
    pszVerificationText: check.as_ref().map_or(null(), |c| c.as_ptr()),
    pfCallback: Some(on_note),
    lpCallbackData: owner.is_null() as isize,
    ..Default::default()
  };
  if cancel.is_some() {
    c.dwFlags |= TDF_ALLOW_DIALOG_CANCELLATION;
  }

  if !owner.is_null() {
    c.dwFlags |= TDF_POSITION_RELATIVE_TO_WINDOW;
  }

  if a.buttons.iter().any(|b| b.role == ButtonRole::Destructive) {
    c.Anonymous1.pszMainIcon = TD_WARNING_ICON;
  }

  let (mut pressed, mut checked) = (0i32, 0 as BOOL);
  let mut cookie = 0usize;
  let hr = unsafe {
    ActivateActCtx(ctx, &mut cookie);
    let hr = show(&c, &mut pressed, null_mut(), &mut checked);
    DeactivateActCtx(0, cookie);
    hr
  };
  if hr < 0 {
    say!(Warn, "TaskDialogIndirect failed ({hr:#x}): {}", a.title);
    return (None, false);
  }

  let button = match pressed {
    IDCANCEL => cancel,
    n => usize::try_from(n - FIRST).ok().filter(|&i| i < a.buttons.len()),
  };

  (button, checked != 0)
}

/// The dialog's notifications: one owned by no window comes to the front as it is made, above
/// the others, as a message box with `MB_TOPMOST | MB_SETFOREGROUND` does.
unsafe extern "system" fn on_note(
  hwnd: HWND,
  msg: u32,
  _: WPARAM,
  _: LPARAM,
  front: isize,
) -> HRESULT {
  if msg == TDN_CREATED as u32 && front != 0 {
    unsafe {
      SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE);
      SetForegroundWindow(hwnd);
    }
  }

  0
}

/// The activation context of Common Controls 6 and its `TaskDialogIndirect`, made once; `None`
/// when Windows has neither.
fn comctl6() -> Option<(HANDLE, TaskDialogIndirect)> {
  thread_local!(static FOUND: OnceCell<Option<(HANDLE, TaskDialogIndirect)>> = const { OnceCell::new() });
  FOUND.with(|f| *f.get_or_init(load))
}

fn load() -> Option<(HANDLE, TaskDialogIndirect)> {
  let mut dir = [0u16; 260];
  let n = unsafe { GetSystemDirectoryW(dir.as_mut_ptr(), dir.len() as u32) } as usize;
  let path = wide(&format!("{}\\shell32.dll", String::from_utf16_lossy(dir.get(..n)?)));
  let actctx = ACTCTXW {
    cbSize: size_of::<ACTCTXW>() as u32,
    dwFlags: RESOURCE_NAME_VALID,
    lpSource: path.as_ptr(),
    lpResourceName: SHELL32_MANIFEST as *const u16,
    ..Default::default()
  };
  let ctx = unsafe { CreateActCtxW(&actctx) };
  if ctx == INVALID_HANDLE_VALUE {
    return None;
  }

  let mut cookie = 0usize;
  let f = unsafe {
    ActivateActCtx(ctx, &mut cookie);
    let lib = LoadLibraryW(wide("comctl32.dll").as_ptr());
    let f =
      if lib.is_null() { None } else { GetProcAddress(lib, c"TaskDialogIndirect".as_ptr().cast()) };
    DeactivateActCtx(0, cookie);
    f
  };
  // SAFETY: comctl32's TaskDialogIndirect, of this signature (commctrl.h).
  f.map(|f| (ctx, unsafe { std::mem::transmute::<Proc, TaskDialogIndirect>(f) }))
}
