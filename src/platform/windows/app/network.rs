// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The network on Windows ([crate::system]): the Network List Manager's connectivity, read by
//! `GetConnectivity` and told by an `INetworkListManagerEvents` of our own advised on its
//! connection point from the main thread, in OLE's apartment as the audio client is, so its calls
//! come in through the message loop. The COM interfaces called by vtable slot as in
//! [super::super::text], in the order of `netlistmgr.h` and `ocidl.h`.

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::System::Com::{
  CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows_sys::core::{GUID, HRESULT};

use super::super::text::{Com, E_NOINTERFACE, IID_IUNKNOWN, call, iid, out};
use crate::system::{State, told};

const CLSID_NETWORK_LIST_MANAGER: u128 = 0xdcb00c01_570f_4a9b_8d69_199fdba5723b;
const IID_NETWORK_LIST_MANAGER: u128 = 0xdcb00000_570f_4a9b_8d69_199fdba5723b;
const IID_EVENTS: u128 = 0xdcb00001_570f_4a9b_8d69_199fdba5723b;
const IID_CONNECTION_POINTS: u128 = 0xb196b284_bab4_101a_b69c_00aa00341d07;

// Vtable slots (IUnknown is 0–2, IDispatch 3–6): INetworkListManager's GetConnectivity,
// IConnectionPointContainer's FindConnectionPoint, IConnectionPoint's Advise and Unadvise.
const GET_CONNECTIVITY: usize = 13;
const FIND_CONNECTION_POINT: usize = 4;
const ADVISE: usize = 5;
const UNADVISE: usize = 6;

/// `NLM_CONNECTIVITY`'s bits past the subnet: a gateway, to a routed network or the internet,
/// over IPv4 or IPv6.
const ROUTED: i32 = 0x20 | 0x40 | 0x200 | 0x400;

thread_local! {
  /// The connection point our sink is advised on, and its cookie, while the network is watched.
  static POINT: RefCell<Option<(Com, u32)>> = const { RefCell::new(None) };
}

type This = *mut c_void;

/// `INetworkListManagerEvents`'s vtable.
#[repr(C)]
struct SinkVtbl {
  query: unsafe extern "system" fn(This, *const GUID, *mut *mut c_void) -> HRESULT,
  add_ref: unsafe extern "system" fn(This) -> u32,
  release: unsafe extern "system" fn(This) -> u32,
  changed: unsafe extern "system" fn(This, i32) -> HRESULT,
}

/// The one sink: static, so its references aren't counted and it is never freed.
#[repr(C)]
struct Sink(&'static SinkVtbl);

static SINK: Sink = Sink(&SinkVtbl { query, add_ref: one, release: one, changed });

fn sink() -> *mut c_void {
  (&raw const SINK).cast_mut().cast()
}

unsafe extern "system" fn query(this: This, riid: *const GUID, out: *mut *mut c_void) -> HRESULT {
  let ok = matches!(iid(unsafe { &*riid }), IID_IUNKNOWN | IID_EVENTS);
  unsafe { *out = if ok { this } else { null_mut() } };
  if ok { 0 } else { E_NOINTERFACE }
}

unsafe extern "system" fn one(_: This) -> u32 {
  1
}

/// The connectivity changed: online when routed.
unsafe extern "system" fn changed(_: This, connectivity: i32) -> HRESULT {
  told(State::Online, routed(connectivity));
  0
}

fn routed(connectivity: i32) -> bool {
  connectivity & ROUTED != 0
}

fn manager() -> Option<Com> {
  let (clsid, iid) =
    (GUID::from_u128(CLSID_NETWORK_LIST_MANAGER), GUID::from_u128(IID_NETWORK_LIST_MANAGER));
  out(|p| unsafe { CoCreateInstance(&clsid, null_mut(), CLSCTX_ALL, &iid, p) })
}

/// Our sink advised on the manager's connection point for its events, on the main thread.
pub fn watch() -> Result<(), String> {
  if POINT.with_borrow(Option::is_some) {
    return Ok(());
  }

  // OLE's apartment, as for the audio client ([super::hardware]).
  super::ole();
  let manager = manager().ok_or("no NetworkListManager")?;
  let points = GUID::from_u128(IID_CONNECTION_POINTS);
  let points =
    out(|p| unsafe { call!(manager, 0, (*const GUID, *mut *mut c_void) -> HRESULT; &points, p) })
      .ok_or("no IConnectionPointContainer")?;
  let events = GUID::from_u128(IID_EVENTS);
  let point = out(|p| unsafe {
    call!(points, FIND_CONNECTION_POINT, (*const GUID, *mut *mut c_void) -> HRESULT; &events, p)
  })
  .ok_or("no connection point for INetworkListManagerEvents")?;
  let mut cookie = 0u32;
  let hr = unsafe { call!(point, ADVISE, (*mut c_void, *mut u32) -> HRESULT; sink(), &mut cookie) };
  if hr < 0 {
    return Err(format!("Advise failed ({hr:#x})"));
  }

  POINT.set(Some((point, cookie)));
  Ok(())
}

pub fn unwatch() {
  if let Some((point, cookie)) = POINT.take() {
    unsafe { call!(point, UNADVISE, (u32) -> HRESULT; cookie) };
  }
}

/// The manager's connectivity, routed; online when COM can't tell, as only an offline answer is
/// sure. COM in a single-threaded apartment for the call, undone after, so the main thread's OLE
/// can start later; a thread in the MTA has it already (RPC_E_CHANGED_MODE).
pub fn online() -> bool {
  let init = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) } >= 0;
  let mut c = 0i32;
  let read =
    manager().map(|m| unsafe { call!(m, GET_CONNECTIVITY, (*mut i32) -> HRESULT; &mut c) });
  if init {
    unsafe { CoUninitialize() };
  }

  match read {
    Some(0..) => routed(c),
    _ => true,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn connectivity() {
    assert!(!routed(0), "disconnected");
    assert!(!routed(0x1 | 0x10), "a subnet alone, no gateway");
    assert!(routed(0x10 | 0x40), "the internet over IPv4");
    assert!(routed(0x200), "a routed network over IPv6");
    let mut out = null_mut();
    let riid = GUID::from_u128(IID_EVENTS);
    assert_eq!(unsafe { (SINK.0.query)(sink(), &riid, &mut out) }, 0);
    assert_eq!(out, sink());
    let other = GUID::from_u128(IID_CONNECTION_POINTS);
    assert_eq!(unsafe { (SINK.0.query)(sink(), &other, &mut out) }, E_NOINTERFACE);
    // The test machine's network, whatever it is, is read.
    let _ = online();
  }
}
