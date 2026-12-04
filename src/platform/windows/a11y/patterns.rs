// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The control patterns of an element: what a node of each role does for a client (Invoke,
//! Toggle, the selection, a value or a number, ExpandCollapse, a dialog's Window, scrolling),
//! their properties read from the snapshot, their methods sent to the runtime as actions.
//!
//! Each pattern is an interface of the element ([super::element]), its vtable at its place
//! there: a client asks for it by id ([Pattern::of]) and gets it when its node has it
//! ([supports]). Ported in part from AccessKit (MIT / Apache-2.0), `accesskit_windows` 0.35,
//! `node.rs` (`patterns!`, the providers' methods).

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{E_INVALIDARG, S_OK};
use windows_sys::Win32::System::Com::SAFEARRAY;
use windows_sys::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows_sys::Win32::System::Variant::VT_UNKNOWN;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::core::{BOOL, BSTR, HRESULT, PCWSTR};

use super::element::{Element, OWN, Out, Prop, This, Unknown, bstr, el, put, unknown, write};
use super::{INVALID, REFUSED, Snapshot, text};
use crate::ui::a11y::{Scrolled, State, Value};
use crate::ui::{Action, Role};

/// The patterns, in the order of their interfaces in an element after its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pattern {
  Invoke,
  Toggle,
  SelectionItem,
  Selection,
  Value,
  RangeValue,
  ExpandCollapse,
  Window,
  ScrollItem,
  Scroll,
  Text,
}

pub(super) const COUNT: usize = 11;

/// Each pattern's id and interface's IID.
const IDS: [(Pattern, UIA_PATTERN_ID, u128); COUNT] = [
  (Pattern::Invoke, UIA_InvokePatternId, 0x54fcb24b_e18e_47a2_b4d3_eccbe77599a2),
  (Pattern::Toggle, UIA_TogglePatternId, 0x56d00bd0_c4f4_433c_a836_1a52a57e0892),
  (Pattern::SelectionItem, UIA_SelectionItemPatternId, 0x2acad808_b2d4_452d_a407_91ff1ad167b2),
  (Pattern::Selection, UIA_SelectionPatternId, 0xfb8b03af_3bdf_48d4_bd36_1a65793be168),
  (Pattern::Value, UIA_ValuePatternId, 0xc7935180_6fb3_4201_b174_7df73adbf64a),
  (Pattern::RangeValue, UIA_RangeValuePatternId, 0x36dc7aef_33e6_4691_afe1_2be7274b3d33),
  (Pattern::ExpandCollapse, UIA_ExpandCollapsePatternId, 0xd847d3a5_cab0_4a98_8c32_ecb45c59ad24),
  (Pattern::Window, UIA_WindowPatternId, 0x987df77b_db06_4d77_8f8a_86a9c3bb90b9),
  (Pattern::ScrollItem, UIA_ScrollItemPatternId, 0x2360c714_4bf1_4b26_ba65_9b21316127eb),
  (Pattern::Scroll, UIA_ScrollPatternId, 0xb38b8077_1fc3_42a5_8cae_d40c2215055a),
  (Pattern::Text, UIA_TextPatternId, 0x3589c92c_63f3_4367_99bb_ada653b77cf2),
];

impl Pattern {
  /// The pattern of id `id`, if nimbo has it.
  pub fn of(id: UIA_PATTERN_ID) -> Option<Self> {
    IDS.iter().find(|p| p.1 == id).map(|p| p.0)
  }

  /// Its interface's place in an element.
  pub const fn slot(self) -> usize {
    OWN + self as usize
  }
}

/// The place of the pattern interface of IID `iid`.
pub(super) fn slot(iid: u128) -> Option<usize> {
  IDS.iter().find(|p| p.2 == iid).map(|p| p.0.slot())
}

/// Whether node `i` has pattern `p`, from its role and state (accesskit_windows `node.rs`,
/// `is_*_pattern_supported`); a disabled node has them too, its methods refuse.
pub(super) fn supports(s: &Snapshot, i: u32, p: Pattern) -> bool {
  use Role::*;
  let n = s.node(i);
  let (r, v) = (n.props.role, &n.props.value);
  match p {
    Pattern::Invoke => matches!(r, Button | Link | MenuItem),
    Pattern::Toggle => matches!(r, CheckBox | Switch),
    Pattern::SelectionItem => matches!(r, RadioButton | Tab | Row),
    Pattern::Selection => matches!(r, List | TabList | RadioGroup | PopUpButton),
    // A secure field's value is none: it takes a new one, and reads empty.
    Pattern::Value => matches!(v, Value::Text(_)) || r == SecureTextField,
    Pattern::RangeValue => matches!(v, Value::Number { .. }),
    Pattern::ExpandCollapse => {
      let opens = n.props.has(State::Expanded) || n.props.has(State::HasPopup);
      matches!(r, PopUpButton | DisclosureTriangle) || r != Menu && opens
    }
    Pattern::Window => r == Dialog,
    Pattern::ScrollItem => s.scrolled[i as usize],
    Pattern::Scroll => n.scroll.is_some_and(|s| s.max.iter().any(|&m| m > 0.0)),
    Pattern::Text => matches!(r, TextField | TextArea) && matches!(v, Value::Text(_)),
  }
}

/// A number's step up and down: a slider's own; a tenth of its range for a page.
fn steps(s: &Snapshot, i: u32) -> Option<(f64, f64)> {
  let p = &s.node(i).props;
  let Value::Number { min, max, .. } = p.value else { return None };
  let small = p.step.unwrap_or((max - min) / 100.0);
  Some((small, small.max((max - min) / 10.0)))
}

/// The selected items of a container: those inside it not inside another, or a pop-up's menu's.
fn selection(s: &Snapshot, i: u32) -> Vec<u32> {
  let n = s.node(i);
  let (from, to) = match n.props.role {
    Role::PopUpButton if n.props.has(State::Expanded) => {
      let menu = (i + 1..s.tree.nodes.len() as u32).find(|&k| s.node(k).props.role == Role::Menu);
      menu.map_or((0, 0), |m| (m + 1, s.node(m).end))
    }
    Role::PopUpButton => (0, 0),
    _ => (i + 1, n.end),
  };

  let mine = |k: u32| {
    let mut up = s.node(k).parent;
    while let Some(u) = up.filter(|&u| u != i && from <= u) {
      if supports(s, u, Pattern::Selection) {
        return false;
      }

      up = s.node(u).parent;
    }

    true
  };
  (from..to).filter(|&k| s.selected(k) && mine(k)).collect()
}

/// Scroll percent and view size on axis `ax` of a scroll ([Snapshot]'s node `i`).
fn scroll(s: &Snapshot, i: u32, ax: usize) -> Option<(f64, f64, bool)> {
  let sc = s.node(i).scroll?;
  let (o, m, v) = (sc.offset[ax] as f64, sc.max[ax] as f64, sc.view[ax] as f64);
  let on = m > 0.0;
  let pct = if on { (o / m * 100.0).clamp(0.0, 100.0) } else { UIA_ScrollPatternNoScroll };
  Some((pct, if on { v / (v + m) * 100.0 } else { 100.0 }, on))
}

/// Property `id` of node `i`'s patterns, when it has them ([supports]).
pub(super) fn prop(s: &Snapshot, i: u32, id: UIA_PROPERTY_ID) -> Option<Prop<'_>> {
  state_prop(s, i, id).or_else(|| number_prop(s, i, id)).or_else(|| window_prop(s, i, id)).or_else(
    || {
      let (ax, what) = match id {
        UIA_ScrollHorizontalScrollPercentPropertyId => (0, 0),
        UIA_ScrollVerticalScrollPercentPropertyId => (1, 0),
        UIA_ScrollHorizontalViewSizePropertyId => (0, 1),
        UIA_ScrollVerticalViewSizePropertyId => (1, 1),
        UIA_ScrollHorizontallyScrollablePropertyId => (0, 2),
        UIA_ScrollVerticallyScrollablePropertyId => (1, 2),
        _ => return None,
      };

      let (pct, view, on) = scroll(s, i, ax).filter(|_| supports(s, i, Pattern::Scroll))?;
      [Prop::Num(pct), Prop::Num(view), Prop::Bool(on)].into_iter().nth(what)
    },
  )
}

/// A toggle's state, an item's selection, a container's, a text value, an open state.
fn state_prop(s: &Snapshot, i: u32, id: UIA_PROPERTY_ID) -> Option<Prop<'_>> {
  let (n, has) = (s.node(i), |pat| supports(s, i, pat));
  let p = &n.props;
  match id {
    UIA_ToggleToggleStatePropertyId if has(Pattern::Toggle) => Some(Prop::Int(match p.value {
      Value::On => ToggleState_On,
      Value::Mixed => ToggleState_Indeterminate,
      _ => ToggleState_Off,
    })),
    UIA_SelectionItemIsSelectedPropertyId if has(Pattern::SelectionItem) => {
      Some(Prop::Bool(s.selected(i)))
    }
    UIA_SelectionCanSelectMultiplePropertyId if has(Pattern::Selection) => {
      Some(Prop::Bool(p.has(State::MultiSelectable)))
    }
    UIA_SelectionIsSelectionRequiredPropertyId if has(Pattern::Selection) => {
      Some(Prop::Bool(matches!(p.role, Role::TabList | Role::RadioGroup | Role::PopUpButton)))
    }
    UIA_ValueValuePropertyId if has(Pattern::Value) => {
      let secure = p.role == Role::SecureTextField;
      Some(Prop::str(if secure { "" } else { s.spoken(i).1 }))
    }
    UIA_ValueIsReadOnlyPropertyId if has(Pattern::Value) => {
      Some(Prop::Bool(!n.can(&Action::SetValue(String::new()))))
    }
    UIA_ExpandCollapseExpandCollapseStatePropertyId if has(Pattern::ExpandCollapse) => {
      let open = p.has(State::Expanded);
      Some(Prop::Int([ExpandCollapseState_Collapsed, ExpandCollapseState_Expanded][open as usize]))
    }
    _ => None,
  }
}

/// A number's value, range, steps, and whether a client can set it.
fn number_prop(s: &Snapshot, i: u32, id: UIA_PROPERTY_ID) -> Option<Prop<'_>> {
  let n = s.node(i);
  let Value::Number { now, min, max } = n.props.value else { return None };
  let (small, large) = steps(s, i)?;
  Some(Prop::Num(match id {
    UIA_RangeValueIsReadOnlyPropertyId => return Some(Prop::Bool(!n.can(&Action::Increment))),
    UIA_RangeValueValuePropertyId => now,
    UIA_RangeValueMinimumPropertyId => min,
    UIA_RangeValueMaximumPropertyId => max,
    UIA_RangeValueSmallChangePropertyId => small,
    UIA_RangeValueLargeChangePropertyId => large,
    _ => return None,
  }))
}

/// A dialog's window: modal, on top of its window, never maximized nor minimized.
fn window_prop(s: &Snapshot, i: u32, id: UIA_PROPERTY_ID) -> Option<Prop<'_>> {
  if !supports(s, i, Pattern::Window) {
    return None;
  }

  match id {
    UIA_WindowIsModalPropertyId => Some(Prop::Bool(s.node(i).props.has(State::Modal))),
    UIA_WindowIsTopmostPropertyId => Some(Prop::Bool(true)),
    UIA_WindowCanMaximizePropertyId | UIA_WindowCanMinimizePropertyId => Some(Prop::Bool(false)),
    UIA_WindowWindowVisualStatePropertyId => Some(Prop::Int(WindowVisualState_Normal)),
    UIA_WindowWindowInteractionStatePropertyId => {
      Some(Prop::Int(WindowInteractionState_ReadyForUserInteraction))
    }
    _ => None,
  }
}

// MARK: Reading

/// Property `id` of the element whose `K`th interface `this` is.
fn read<const K: usize>(this: This, id: UIA_PROPERTY_ID) -> Option<Prop<'static>> {
  unsafe { el::<K>(this) }.get(|s, i, _| Some(prop(s, i, id).map(Prop::owned))).flatten()
}

unsafe fn int<const K: usize>(this: This, id: UIA_PROPERTY_ID, out: *mut i32) -> HRESULT {
  write(out, read::<K>(this, id).and_then(|p| if let Prop::Int(v) = p { Some(v) } else { None }))
}

unsafe fn num<const K: usize>(this: This, id: UIA_PROPERTY_ID, out: *mut f64) -> HRESULT {
  write(out, read::<K>(this, id).and_then(|p| if let Prop::Num(v) = p { Some(v) } else { None }))
}

unsafe fn boolean<const K: usize>(this: This, id: UIA_PROPERTY_ID, out: *mut BOOL) -> HRESULT {
  let v = read::<K>(this, id).and_then(|p| if let Prop::Bool(v) = p { Some(v) } else { None });
  write(out, v.map(BOOL::from))
}

/// Sends `a` to the element's node: refused when it doesn't take it (disabled).
fn act(e: &Element, a: Action) -> HRESULT {
  if e.act(a) { S_OK } else { REFUSED }
}

/// A SAFEARRAY of the elements of nodes `of`, as clients get a selection.
pub(super) fn elements(
  e: &Element,
  of: impl FnOnce(&Snapshot, u32) -> Vec<u32>,
) -> Option<*mut SAFEARRAY> {
  e.with(|sh, s, i| {
    let all: Vec<_> = of(s, i?).into_iter().filter_map(|k| sh.of(s, Some(k))).collect();
    unsafe {
      let a = SafeArrayCreateVector(VT_UNKNOWN, 0, all.len() as u32);
      for (c, k) in all.iter().zip(0i32..) {
        // The array takes a reference of its own.
        SafeArrayPutElement(a, &k, c.ptr());
      }

      Some(a)
    }
  })
}

// MARK: IInvokeProvider

const INVOKE: usize = Pattern::Invoke.slot();

#[repr(C)]
struct InvokeVtbl {
  base: Unknown,
  invoke: unsafe extern "system" fn(This) -> HRESULT,
}

static INVOKE_VTBL: InvokeVtbl = InvokeVtbl { base: unknown::<INVOKE>(), invoke };

unsafe extern "system" fn invoke(this: This) -> HRESULT {
  let e = unsafe { el::<INVOKE>(this) };
  let hr = act(e, Action::Press);
  if hr == S_OK {
    e.told(UIA_Invoke_InvokedEventId);
  }

  hr
}

// MARK: IToggleProvider

const TOGGLE: usize = Pattern::Toggle.slot();

#[repr(C)]
struct ToggleVtbl {
  base: Unknown,
  toggle: unsafe extern "system" fn(This) -> HRESULT,
  state: unsafe extern "system" fn(This, *mut ToggleState) -> HRESULT,
}

static TOGGLE_VTBL: ToggleVtbl = ToggleVtbl { base: unknown::<TOGGLE>(), toggle, state };

unsafe extern "system" fn toggle(this: This) -> HRESULT {
  act(unsafe { el::<TOGGLE>(this) }, Action::Press)
}

unsafe extern "system" fn state(this: This, out: *mut ToggleState) -> HRESULT {
  unsafe { int::<TOGGLE>(this, UIA_ToggleToggleStatePropertyId, out) }
}

// MARK: ISelectionItemProvider

const ITEM: usize = Pattern::SelectionItem.slot();

#[repr(C)]
struct ItemVtbl {
  base: Unknown,
  select: unsafe extern "system" fn(This) -> HRESULT,
  add: unsafe extern "system" fn(This) -> HRESULT,
  remove: unsafe extern "system" fn(This) -> HRESULT,
  is_selected: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
  container: unsafe extern "system" fn(This, Out) -> HRESULT,
}

static ITEM_VTBL: ItemVtbl =
  ItemVtbl { base: unknown::<ITEM>(), select, add, remove, is_selected, container };

/// The nearest container with the Selection pattern around item `i`.
fn owner(s: &Snapshot, i: u32) -> Option<u32> {
  let mut up = std::iter::successors(s.node(i).parent, |&u| s.node(u).parent);
  up.find(|&u| supports(s, u, Pattern::Selection))
}

/// Whether item `i` is selected, whether others of its container are, and whether that takes
/// several.
fn picked(s: &Snapshot, i: u32) -> (bool, bool, bool) {
  let up = owner(s, i);
  let others = up.is_some_and(|u| selection(s, u).iter().any(|&k| k != i));
  let multi = up.is_some_and(|u| s.node(u).props.has(State::MultiSelectable));
  (s.selected(i), others, multi)
}

/// Selects it alone with a press, as a click does; selected alone already, it stays so.
unsafe extern "system" fn select(this: This) -> HRESULT {
  let e = unsafe { el::<ITEM>(this) };
  match e.get(|s, i, _| Some(picked(s, i))) {
    Some((true, false, _)) => S_OK,
    Some(_) => act(e, Action::Press),
    None => super::GONE,
  }
}

/// Adds it to the selection: a Ctrl-click in a list of several ([Action::ToggleSelection]),
/// else only to none, with a click.
unsafe extern "system" fn add(this: This) -> HRESULT {
  let e = unsafe { el::<ITEM>(this) };
  match e.get(|s, i, _| Some(picked(s, i))) {
    Some((true, ..)) => S_OK,
    Some((false, _, true)) => act(e, Action::ToggleSelection),
    Some((false, false, _)) => act(e, Action::Press),
    Some((false, true, _)) => INVALID,
    None => super::GONE,
  }
}

/// Takes it out with a Ctrl-click in a list of several; a plain click never clears a selection,
/// so elsewhere the one selected stays.
unsafe extern "system" fn remove(this: This) -> HRESULT {
  let e = unsafe { el::<ITEM>(this) };
  match e.get(|s, i, _| Some(picked(s, i))) {
    Some((true, _, true)) => act(e, Action::ToggleSelection),
    Some((true, ..)) => INVALID,
    Some((false, ..)) => S_OK,
    None => super::GONE,
  }
}

unsafe extern "system" fn is_selected(this: This, out: *mut BOOL) -> HRESULT {
  unsafe { boolean::<ITEM>(this, UIA_SelectionItemIsSelectedPropertyId, out) }
}

/// The nearest container with the Selection pattern around it.
unsafe extern "system" fn container(this: This, out: Out) -> HRESULT {
  let e = unsafe { el::<ITEM>(this) };
  let to = e.with(|sh, s, i| Some(owner(s, i?).and_then(|u| sh.of(s, Some(u)))));
  put(out, to, 0)
}

// MARK: ISelectionProvider

const SELECTION: usize = Pattern::Selection.slot();

#[repr(C)]
struct SelectionVtbl {
  base: Unknown,
  get: unsafe extern "system" fn(This, *mut *mut SAFEARRAY) -> HRESULT,
  multiple: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
  required: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
}

static SELECTION_VTBL: SelectionVtbl =
  SelectionVtbl { base: unknown::<SELECTION>(), get: selected, multiple, required };

unsafe extern "system" fn selected(this: This, out: *mut *mut SAFEARRAY) -> HRESULT {
  let e = unsafe { el::<SELECTION>(this) };
  unsafe { *out = null_mut() };
  write(out, elements(e, selection))
}

unsafe extern "system" fn multiple(this: This, out: *mut BOOL) -> HRESULT {
  unsafe { boolean::<SELECTION>(this, UIA_SelectionCanSelectMultiplePropertyId, out) }
}

unsafe extern "system" fn required(this: This, out: *mut BOOL) -> HRESULT {
  unsafe { boolean::<SELECTION>(this, UIA_SelectionIsSelectionRequiredPropertyId, out) }
}

// MARK: IValueProvider

const VALUE: usize = Pattern::Value.slot();

#[repr(C)]
struct ValueVtbl {
  base: Unknown,
  set: unsafe extern "system" fn(This, PCWSTR) -> HRESULT,
  value: unsafe extern "system" fn(This, *mut BSTR) -> HRESULT,
  read_only: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
}

static VALUE_VTBL: ValueVtbl =
  ValueVtbl { base: unknown::<VALUE>(), set: set_value, value, read_only: value_read_only };

/// A field's new text, as one edit ([Action::SetValue]).
unsafe extern "system" fn set_value(this: This, s: PCWSTR) -> HRESULT {
  if s.is_null() {
    return E_INVALIDARG;
  }

  let len = (0..).take_while(|&k| unsafe { *s.add(k) } != 0).count();
  let text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s, len) });
  act(unsafe { el::<VALUE>(this) }, Action::SetValue(text))
}

unsafe extern "system" fn value(this: This, out: *mut BSTR) -> HRESULT {
  let v = read::<VALUE>(this, UIA_ValueValuePropertyId);
  write(out, v.map(|p| if let Prop::Str(s) = p { bstr(&s) } else { bstr("") }))
}

unsafe extern "system" fn value_read_only(this: This, out: *mut BOOL) -> HRESULT {
  unsafe { boolean::<VALUE>(this, UIA_ValueIsReadOnlyPropertyId, out) }
}

// MARK: IRangeValueProvider

const RANGE: usize = Pattern::RangeValue.slot();

#[repr(C)]
struct RangeVtbl {
  base: Unknown,
  set: unsafe extern "system" fn(This, f64) -> HRESULT,
  value: unsafe extern "system" fn(This, *mut f64) -> HRESULT,
  read_only: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
  max: unsafe extern "system" fn(This, *mut f64) -> HRESULT,
  min: unsafe extern "system" fn(This, *mut f64) -> HRESULT,
  large: unsafe extern "system" fn(This, *mut f64) -> HRESULT,
  small: unsafe extern "system" fn(This, *mut f64) -> HRESULT,
}

static RANGE_VTBL: RangeVtbl = RangeVtbl {
  base: unknown::<RANGE>(),
  set: set_number,
  value: number::<UIA_RangeValueValuePropertyId>,
  read_only: number_read_only,
  max: number::<UIA_RangeValueMaximumPropertyId>,
  min: number::<UIA_RangeValueMinimumPropertyId>,
  large: number::<UIA_RangeValueLargeChangePropertyId>,
  small: number::<UIA_RangeValueSmallChangePropertyId>,
};

/// The steps from `now` to `v` by `step`: how many, and up or not; `None` past 1000, an event
/// each; none to make for a step of 0 (a range of one value).
pub(super) fn steps_to(now: f64, v: f64, step: f64) -> Option<(usize, bool)> {
  if v == now || step <= 0.0 {
    return Some((0, false));
  }

  let n = ((v - now) / step).round();
  (n.abs() <= 1000.0).then_some((n.abs() as usize, n > 0.0))
}

/// A new number, as the steps a key makes ([Action::Increment]): the nearest the steps reach;
/// refused when that takes over 1000 of them.
unsafe extern "system" fn set_number(this: This, v: f64) -> HRESULT {
  let e = unsafe { el::<RANGE>(this) };
  let now = e.get(|s, i, n| match n.props.value {
    Value::Number { now, min, max } => Some((now, min, max, steps(s, i)?.0)),
    _ => None,
  });
  let Some((now, min, max, step)) = now else { return super::GONE };
  if !(min..=max).contains(&v) {
    return E_INVALIDARG;
  }

  let Some((n, up)) = steps_to(now, v, step) else { return INVALID };
  let a = if up { Action::Increment } else { Action::Decrement };
  if n == 0 || e.act_n(a, n) { S_OK } else { REFUSED }
}

unsafe extern "system" fn number<const ID: UIA_PROPERTY_ID>(this: This, out: *mut f64) -> HRESULT {
  unsafe { num::<RANGE>(this, ID, out) }
}

unsafe extern "system" fn number_read_only(this: This, out: *mut BOOL) -> HRESULT {
  unsafe { boolean::<RANGE>(this, UIA_RangeValueIsReadOnlyPropertyId, out) }
}

// MARK: IExpandCollapseProvider

const EXPAND: usize = Pattern::ExpandCollapse.slot();

#[repr(C)]
struct ExpandVtbl {
  base: Unknown,
  expand: unsafe extern "system" fn(This) -> HRESULT,
  collapse: unsafe extern "system" fn(This) -> HRESULT,
  state: unsafe extern "system" fn(This, *mut ExpandCollapseState) -> HRESULT,
}

static EXPAND_VTBL: ExpandVtbl =
  ExpandVtbl { base: unknown::<EXPAND>(), expand, collapse, state: expanded };

/// Opens or closes it with a press, as a click does, when it is not so already.
fn open(this: This, to: bool) -> HRESULT {
  let e = unsafe { el::<EXPAND>(this) };
  match e.get(|_, _, n| Some(n.props.has(State::Expanded))) {
    Some(now) if now == to => S_OK,
    Some(_) => act(e, Action::Press),
    None => super::GONE,
  }
}

unsafe extern "system" fn expand(this: This) -> HRESULT {
  open(this, true)
}

unsafe extern "system" fn collapse(this: This) -> HRESULT {
  open(this, false)
}

unsafe extern "system" fn expanded(this: This, out: *mut ExpandCollapseState) -> HRESULT {
  unsafe { int::<EXPAND>(this, UIA_ExpandCollapseExpandCollapseStatePropertyId, out) }
}

// MARK: IWindowProvider

const WINDOW: usize = Pattern::Window.slot();

#[repr(C)]
struct WindowVtbl {
  base: Unknown,
  set_visual_state: unsafe extern "system" fn(This, WindowVisualState) -> HRESULT,
  close: unsafe extern "system" fn(This) -> HRESULT,
  wait: unsafe extern "system" fn(This, i32, *mut BOOL) -> HRESULT,
  can_maximize: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
  can_minimize: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
  modal: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
  visual_state: unsafe extern "system" fn(This, *mut WindowVisualState) -> HRESULT,
  interaction: unsafe extern "system" fn(This, *mut WindowInteractionState) -> HRESULT,
  topmost: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
}

static WINDOW_VTBL: WindowVtbl = WindowVtbl {
  base: unknown::<WINDOW>(),
  set_visual_state,
  close,
  wait,
  can_maximize: window_bool::<UIA_WindowCanMaximizePropertyId>,
  can_minimize: window_bool::<UIA_WindowCanMinimizePropertyId>,
  modal: window_bool::<UIA_WindowIsModalPropertyId>,
  visual_state: window_int::<UIA_WindowWindowVisualStatePropertyId>,
  interaction: window_int::<UIA_WindowWindowInteractionStatePropertyId>,
  topmost: window_bool::<UIA_WindowIsTopmostPropertyId>,
};

/// A dialog in a window is shown as it is: normal only.
unsafe extern "system" fn set_visual_state(_: This, s: WindowVisualState) -> HRESULT {
  if s == WindowVisualState_Normal { S_OK } else { INVALID }
}

/// A dialog in the window closes as Escape closes it, its cancel button's answer told to the app
/// ([Action::Cancel]); the window's own Close is the system's, its title bar's WM_CLOSE.
unsafe extern "system" fn close(this: This) -> HRESULT {
  act(unsafe { el::<WINDOW>(this) }, Action::Cancel)
}

unsafe extern "system" fn wait(_: This, _: i32, out: *mut BOOL) -> HRESULT {
  unsafe { *out = 1 };
  S_OK
}

unsafe extern "system" fn window_bool<const ID: UIA_PROPERTY_ID>(
  this: This,
  out: *mut BOOL,
) -> HRESULT {
  unsafe { boolean::<WINDOW>(this, ID, out) }
}

unsafe extern "system" fn window_int<const ID: UIA_PROPERTY_ID>(
  this: This,
  out: *mut i32,
) -> HRESULT {
  unsafe { int::<WINDOW>(this, ID, out) }
}

// MARK: IScrollItemProvider

const SCROLL_ITEM: usize = Pattern::ScrollItem.slot();

#[repr(C)]
struct ScrollItemVtbl {
  base: Unknown,
  scroll_into_view: unsafe extern "system" fn(This) -> HRESULT,
}

static SCROLL_ITEM_VTBL: ScrollItemVtbl =
  ScrollItemVtbl { base: unknown::<SCROLL_ITEM>(), scroll_into_view };

unsafe extern "system" fn scroll_into_view(this: This) -> HRESULT {
  let e = unsafe { el::<SCROLL_ITEM>(this) };
  if e.act(Action::ScrollToVisible) { S_OK } else { INVALID }
}

// MARK: IScrollProvider

const SCROLL: usize = Pattern::Scroll.slot();

#[repr(C)]
struct ScrollVtbl {
  base: Unknown,
  scroll: unsafe extern "system" fn(This, ScrollAmount, ScrollAmount) -> HRESULT,
  set_percent: unsafe extern "system" fn(This, f64, f64) -> HRESULT,
  h_percent: unsafe extern "system" fn(This, *mut f64) -> HRESULT,
  v_percent: unsafe extern "system" fn(This, *mut f64) -> HRESULT,
  h_view: unsafe extern "system" fn(This, *mut f64) -> HRESULT,
  v_view: unsafe extern "system" fn(This, *mut f64) -> HRESULT,
  h_scrollable: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
  v_scrollable: unsafe extern "system" fn(This, *mut BOOL) -> HRESULT,
}

static SCROLL_VTBL: ScrollVtbl = ScrollVtbl {
  base: unknown::<SCROLL>(),
  scroll: scroll_by,
  set_percent,
  h_percent: scroll_num::<UIA_ScrollHorizontalScrollPercentPropertyId>,
  v_percent: scroll_num::<UIA_ScrollVerticalScrollPercentPropertyId>,
  h_view: scroll_num::<UIA_ScrollHorizontalViewSizePropertyId>,
  v_view: scroll_num::<UIA_ScrollVerticalViewSizePropertyId>,
  h_scrollable: scroll_bool::<UIA_ScrollHorizontallyScrollablePropertyId>,
  v_scrollable: scroll_bool::<UIA_ScrollVerticallyScrollablePropertyId>,
};

/// The small step of a scroll, in points: about three lines, as a wheel's notch.
const LINE: f32 = 40.0;

/// The points `a` moves an axis whose view is `view` long: a line or a page, back or on; none
/// for no amount, `None` for an amount UIA doesn't have.
pub(super) fn amount(a: ScrollAmount, view: f32) -> Option<f32> {
  Some(match a {
    ScrollAmount_NoAmount => 0.0,
    ScrollAmount_SmallIncrement => LINE,
    ScrollAmount_SmallDecrement => -LINE,
    ScrollAmount_LargeIncrement => view.max(LINE),
    ScrollAmount_LargeDecrement => -view.max(LINE),
    _ => return None,
  })
}

/// Moves the content by `d` points on each axis; an axis that doesn't scroll moves none.
fn scroll_points(e: &Element, d: impl FnOnce(&Scrolled) -> Option<[f32; 2]>) -> HRESULT {
  let Some(sc) = e.get(|_, _, n| n.scroll) else { return super::GONE };
  let Some([x, y]) = d(&sc) else { return E_INVALIDARG };
  let off = |ax: usize, v: f32| v != 0.0 && sc.max[ax] <= 0.0;
  if off(0, x) || off(1, y) {
    return INVALID;
  }

  if e.act(Action::ScrollBy(x.round() as i32, y.round() as i32)) { S_OK } else { INVALID }
}

unsafe extern "system" fn scroll_by(this: This, h: ScrollAmount, v: ScrollAmount) -> HRESULT {
  let e = unsafe { el::<SCROLL>(this) };
  scroll_points(e, |sc| Some([amount(h, sc.view[0])?, amount(v, sc.view[1])?]))
}

/// Scrolls to `h` and `v` percent of each axis' extent; [UIA_ScrollPatternNoScroll] leaves one.
unsafe extern "system" fn set_percent(this: This, h: f64, v: f64) -> HRESULT {
  let e = unsafe { el::<SCROLL>(this) };
  scroll_points(e, |sc| {
    let to = |ax: usize, p: f64| match p {
      UIA_ScrollPatternNoScroll => Some(0.0),
      p if (0.0..=100.0).contains(&p) => Some(p as f32 / 100.0 * sc.max[ax] - sc.offset[ax]),
      _ => None,
    };
    Some([to(0, h)?, to(1, v)?])
  })
}

unsafe extern "system" fn scroll_num<const ID: UIA_PROPERTY_ID>(
  this: This,
  out: *mut f64,
) -> HRESULT {
  unsafe { num::<SCROLL>(this, ID, out) }
}

unsafe extern "system" fn scroll_bool<const ID: UIA_PROPERTY_ID>(
  this: This,
  out: *mut BOOL,
) -> HRESULT {
  unsafe { boolean::<SCROLL>(this, ID, out) }
}

/// Every pattern's vtable, by its place after the element's own interfaces.
pub(super) static VTBLS: [&Unknown; COUNT] = [
  &INVOKE_VTBL.base,
  &TOGGLE_VTBL.base,
  &ITEM_VTBL.base,
  &SELECTION_VTBL.base,
  &VALUE_VTBL.base,
  &RANGE_VTBL.base,
  &EXPAND_VTBL.base,
  &WINDOW_VTBL.base,
  &SCROLL_ITEM_VTBL.base,
  &SCROLL_VTBL.base,
  &text::TEXT_VTBL.base,
];

#[cfg(test)]
mod tests {
  use super::super::tests::{push, text, window};
  use super::*;
  use crate::ui::Id;

  /// Each role has its patterns: a button Invoke alone, a disclosure ExpandCollapse, a switch
  /// Toggle, a row in a list SelectionItem and ScrollItem in a scrolled one.
  #[test]
  fn roles_have_their_patterns() {
    let s = window(|t| {
      t.nodes[0].scroll = Some(Scrolled { max: [0.0, 10.0], ..Scrolled::default() });
      push(t, None, (Id(7), Role::DisclosureTriangle), "More");
      push(t, None, (Id(8), Role::Switch), "Wi-Fi");
      let pop = push(t, None, (Id(9), Role::PopUpButton), "Size");
      text(t, pop, "Large");
      let field = push(t, None, (Id(10), Role::TextField), "Name");
      text(t, field, "hi");
      let menu = push(t, None, (Id(11), Role::Button), "Actions");
      t.nodes[menu as usize].props.states |= 1 << State::HasPopup as u8;
    });
    let has = |i: u32| -> Vec<Pattern> {
      IDS.iter().map(|p| p.0).filter(|&p| supports(&s, i, p)).collect()
    };

    use Pattern::*;
    assert_eq!(has(0), [Selection, Scroll], "a list");
    assert_eq!(has(1), [SelectionItem, ScrollItem], "a row in it");
    assert_eq!(has(3), [Invoke], "a button");
    assert_eq!(has(4), [Value], "a password field");

    assert_eq!(has(5), [ExpandCollapse], "a disclosure");
    assert_eq!(has(6), [Toggle], "a switch");
    assert_eq!(has(7), [Selection, Value, ExpandCollapse], "a pop-up");
    assert_eq!(has(8), [Value, Text], "a field");
    assert_eq!(has(9), [Invoke, ExpandCollapse], "a menu's button, closed");

    assert_eq!(Pattern::of(UIA_TextPatternId).map(Pattern::slot), Some(13));
    assert_eq!(slot(0x2acad808_b2d4_452d_a407_91ff1ad167b2), Some(5));
  }

  /// A field's value, never a password's; a slider's number and steps; a toggle's state; the
  /// selection; a scroll's percents and view.
  #[test]
  fn patterns_read_the_node() {
    let s = window(|t| {
      t.nodes[2].props.states |= 1 << State::Selected as u8;
      text(t, 4, "secret");
      let slider = push(t, None, (Id(7), Role::Slider), "Volume");
      t.nodes[slider as usize].props.value = Value::Number { now: 30.0, min: 0.0, max: 50.0 };
      t.nodes[slider as usize].props.step = Some(2.0);
      t.nodes[slider as usize].actions |= Action::Increment.bit();
      let check = push(t, None, (Id(8), Role::CheckBox), "Bold");
      t.nodes[check as usize].props.value = Value::Mixed;
      t.nodes[0].scroll = Some(Scrolled {
        offset: [0.0, 25.0],
        max: [0.0, 100.0],
        view: [80.0, 50.0],
        ..Default::default()
      });
    });

    let p = |i, id| prop(&s, i, id);
    assert_eq!(p(4, UIA_ValueValuePropertyId), Some(Prop::str("")));
    assert_eq!(p(4, UIA_ValueIsReadOnlyPropertyId), Some(Prop::Bool(true)), "no SetValue");

    assert_eq!(p(5, UIA_RangeValueValuePropertyId), Some(Prop::Num(30.0)));
    assert_eq!(p(5, UIA_RangeValueSmallChangePropertyId), Some(Prop::Num(2.0)));
    assert_eq!(p(5, UIA_RangeValueLargeChangePropertyId), Some(Prop::Num(5.0)));
    assert_eq!(p(5, UIA_RangeValueIsReadOnlyPropertyId), Some(Prop::Bool(false)));

    assert_eq!(p(6, UIA_ToggleToggleStatePropertyId), Some(Prop::Int(ToggleState_Indeterminate)));
    assert_eq!(p(3, UIA_ToggleToggleStatePropertyId), None, "a button has no toggle");
    assert_eq!(p(2, UIA_SelectionItemIsSelectedPropertyId), Some(Prop::Bool(true)));
    assert_eq!(selection(&s, 0), [2]);
    assert_eq!(p(0, UIA_SelectionCanSelectMultiplePropertyId), Some(Prop::Bool(false)));
    assert_eq!(picked(&s, 1), (false, true, false), "row 1: row 2 is selected, one at a time");
    let multi = window(|t| t.nodes[0].props.states |= 1 << State::MultiSelectable as u8);
    assert_eq!(prop(&multi, 0, UIA_SelectionCanSelectMultiplePropertyId), Some(Prop::Bool(true)));
    assert_eq!(picked(&multi, 1), (false, false, true));

    assert_eq!(p(0, UIA_ScrollVerticalScrollPercentPropertyId), Some(Prop::Num(25.0)));
    assert_eq!(p(0, UIA_ScrollVerticalViewSizePropertyId), Some(Prop::Num(50.0 / 150.0 * 100.0)));
    let none = Some(Prop::Num(UIA_ScrollPatternNoScroll));
    assert_eq!(p(0, UIA_ScrollHorizontalScrollPercentPropertyId), none);
    assert_eq!(p(0, UIA_ScrollHorizontallyScrollablePropertyId), Some(Prop::Bool(false)));
  }

  /// A new number is the steps that reach nearest it; a scroll's amounts are a line or a view.
  #[test]
  fn numbers_and_scrolls_move_by_steps() {
    assert_eq!(steps_to(30.0, 41.0, 2.0), Some((6, true)));
    assert_eq!(steps_to(30.0, 24.9, 2.0), Some((3, false)));
    assert_eq!(steps_to(0.0, 1000.0, 1.0), Some((1000, true)));
    assert_eq!(steps_to(0.0, 10000.0, 1.0), None, "refused, not cut short");
    assert_eq!(steps_to(5.0, 5.0, 0.0), Some((0, false)), "a range of one value");
    assert_eq!(amount(ScrollAmount_LargeIncrement, 300.0), Some(300.0));
    assert_eq!(amount(ScrollAmount_SmallDecrement, 300.0), Some(-LINE));
    assert_eq!(amount(9, 300.0), None);
  }
}
