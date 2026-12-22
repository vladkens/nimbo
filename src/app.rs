// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The seams between an app and the world: events in, a scene out, with the clock, clipboard
//! and waker injected, so one app runs the same in a window (`platform`) and in the
//! headless harness ([crate::harness]).

use std::time::{Duration, Instant};

use crate::a11y::AccessibilityNotification;
use crate::alert::Alert;
pub use crate::clipboard::Clipboard;
use crate::date::DateFormat;
pub use crate::event::{
  Appearance, ColorScheme, Event, Ime, MouseButton, Phase, WHEEL_LINE, Waker,
};
use crate::file_dialog::FileDialog;
use crate::keys::{Binding, CMD, Code, Command, Extent, Key, KeyEvent, Modifiers, Move, NamedKey};
use crate::scene::{Frame, Images, Point, Rect, Scene, Size};
use crate::spell::Make;
use crate::text::TextSystem;
use crate::ui::{
  Action, AutomaticDisclosureGroupStyle, BorderedButtonStyle, ButtonStyle, Click, Cursor,
  DatePickerStyle, DefaultMenuStyle, DisclosureGroupStyle, DragOut, DrawnEditMenu, Float,
  FocusDirection, FrameStats, HelpStyle, Id, InsetListStyle, LinearSliderStyle, ListStyle,
  MenuPickerStyle, MenuStyle, OpenUrl, PickerStyle, Px, Role, RoundedBorderTextFieldStyle,
  SliderStyle, StepperFieldDatePickerStyle, SwitchToggleStyle, Sys, TextFieldStyle, TextInput,
  ToggleStyle, TooltipHelpStyle, Ui, UiState, UnitPoint, drags_window,
};
use crate::window::{Control, WindowControl, WindowState};
use crate::{TitleBar, frame_autosave, open};

/// An application: owns its state, reacts to events and draws the frame from it, as an element
/// tree (`view`), by hand (`paint`), or both. A frame is built only when something changed.
pub trait App {
  /// Handles one input event, after the runtime routed it through the last frame's tree:
  /// `cx` tells what is under the pointer and what was clicked ([Cx::clicked]). Keys, text and
  /// commands come here when the focused element did not use them (the crate's doc has the
  /// order). Returns true when the event was used, which redraws the frame; a key with Cmd that
  /// returns false goes on to the menu (Cmd-Q), an unused key on to text input.
  fn event(&mut self, cx: &mut Cx, ev: &Event) -> bool {
    let _ = (cx, ev);
    false
  }

  /// The app's key bindings, tried after the focused element's: a match comes to
  /// [App::event] as [Event::Command].
  fn keymap(&self) -> &[Binding] {
    &[]
  }

  /// Builds the frame's element tree, which is then laid out and painted. Write it as
  /// `fn view(&mut self, ui: &mut Ui)`, or with `<'a>` on `self` and `Ui` when canvas callbacks
  /// borrow the app's data.
  ///
  /// The view describes the screen from the app's state; it does not decide when it runs. The
  /// runtime may run it any number of times: once or more for an event even when no frame
  /// follows (a pass that delivers a click, a key delivered up the focus chain, a fresh layout
  /// before a key, an input method's query or an assistive action), and up to three passes
  /// within a frame (again when the new layout moved the hover or a virtual list shows rows it
  /// didn't build); and it may skip it, or parts of it, when nothing they read changed. So the
  /// view changes state only in answer to what this pass reports: a [crate::Response]'s
  /// `clicked`, `changed`, `submitted` or the like, [Ui::clicked], a widget's returned value,
  /// each reported to one pass only; or [App::event] does. Never unconditionally: no counter
  /// bumped per call, no work started or I/O done because it ran. Time comes from [Ui::now], a
  /// later frame from [Ui::request_frame_in] or [Cx::after], a period counted once each from
  /// [Ui::timer].
  fn view<'a>(&'a mut self, ui: &mut Ui<'a>) {
    let _ = ui;
  }

  /// Paints over the view, or the whole frame for an app without one.
  fn paint(&mut self, f: &mut Frame) {
    let _ = f;
  }
}

impl<A: App + ?Sized> App for Box<A> {
  fn event(&mut self, cx: &mut Cx, ev: &Event) -> bool {
    (**self).event(cx, ev)
  }

  fn keymap(&self) -> &[Binding] {
    (**self).keymap()
  }

  fn view<'a>(&'a mut self, ui: &mut Ui<'a>) {
    (**self).view(ui)
  }

  fn paint(&mut self, f: &mut Frame) {
    (**self).paint(f)
  }
}

// MARK: Clock

/// Real time in a window, virtual time in the harness (moved only by `Runtime::advance`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Clock {
  Real(Instant),
  Virtual(Duration),
}

impl Clock {
  pub fn real() -> Self {
    Self::Real(Instant::now())
  }

  pub fn now(&self) -> Duration {
    match self {
      Self::Real(start) => start.elapsed(),
      Self::Virtual(t) => *t,
    }
  }
}

// MARK: Runtime

/// What `App::event` gets besides the event: the window, the clock, the clipboard and the
/// pointer routed through the last frame's tree.
pub struct Cx<'a> {
  pub(crate) size: Size,
  pub(crate) scale: f32,
  pub(crate) mouse: Option<Point>,
  pub(crate) now: Duration,
  pub(crate) waker: &'a Waker,
  quit: &'a mut bool,
  redraw: bool,
  ui: &'a mut UiState,
}

impl Cx<'_> {
  /// The view's size in points.
  pub fn size(&self) -> Size {
    self.size
  }

  /// Pixels per point.
  pub fn scale(&self) -> f32 {
    self.scale
  }

  /// The pointer in points, `None` when it is outside the view.
  pub fn mouse(&self) -> Option<Point> {
    self.mouse
  }

  /// Time from the runtime's clock: real in a window, virtual in the harness.
  pub fn now(&self) -> Duration {
    self.now
  }

  /// Wakes the loop from another thread ([Waker]).
  pub fn waker(&self) -> &Waker {
    self.waker
  }

  /// Ends the app (the loop stops, the window closes); the harness records it.
  pub fn quit(&mut self) {
    *self.quit = true;
  }

  /// Redraws the frame though the event goes on as unused (a key shown, then typed).
  pub fn redraw(&mut self) {
    self.redraw = true;
  }

  pub fn clipboard(&mut self) -> &mut dyn Clipboard {
    &mut *self.ui.clipboard
  }

  /// The focused element.
  pub fn focused(&self) -> Option<Id> {
    self.ui.focus()
  }

  /// Moves focus to `id`, or clears it.
  pub fn focus(&mut self, id: Option<Id>) {
    self.ui.set_focus(id);
  }

  /// An element's rect in the last frame.
  pub fn rect(&self, id: Id) -> Option<Rect> {
    self.ui.last.rect(id)
  }

  /// The innermost interactive element under the pointer.
  pub fn target(&self) -> Option<Id> {
    self.ui.hover().first().copied()
  }

  pub fn hovered(&self, id: Id) -> bool {
    self.ui.hovered(id)
  }

  /// The click this event completed, if any.
  pub fn click(&self) -> Option<Click> {
    self.ui.input.click
  }

  /// Whether this event completed a left click on `id`.
  pub fn clicked(&self, id: Id) -> bool {
    self.ui.clicked(id)
  }

  /// Shows `id` pressed for a moment: the button a key stands for.
  pub fn flash(&mut self, id: Id) {
    self.ui.flash(id, self.now);
  }

  /// Asks the window for a content size of `w` × `h` points ([Ui::set_window_size]).
  pub fn set_window_size(&mut self, w: f32, h: f32) {
    self.ui.ask_size(Size::new(w, h), self.size);
  }

  /// Hides the pointer until the mouse moves ([Ui::hide_pointer_until_mouse_moves]): an editor
  /// that takes its keys here.
  pub fn hide_pointer_until_mouse_moves(&mut self) {
    self.ui.hide_pointer(false);
  }

  /// The window the app runs in ([Ui::window]).
  pub fn window(&mut self) -> &mut WindowControl {
    &mut self.ui.window
  }

  /// Asks for a frame `dt` from now: a timer, which the app's view checks the time on.
  pub fn after(&mut self, dt: Duration) {
    let at = self.now + dt;
    self.ui.after = Some(self.ui.after.map_or(at, |d| d.min(at)));
  }
}

/// Drives an app: feeds it events, tracks the pointer and size, and builds a scene when
/// something changed. The window and the harness both own one.
pub(crate) struct Runtime<A> {
  pub app: A,
  pub size: Size,
  pub scale: f32,
  pub mouse: Option<Point>,
  pub scene: Scene,
  pub text: TextSystem,
  pub images: Images,
  /// The element trees: the one being built and the last frame's, laid out.
  pub ui: UiState,
  /// Time the last frame spent in `view`, layout and painting the tree.
  pub ui_times: [Duration; 3],
  /// Times the last frame ran the view: 2 when the hover moved under the new layout.
  pub ui_passes: u32,
  clock: Clock,
  waker: Waker,
  dirty: bool,
  /// An event changed something since the last layout: key routing and input method queries
  /// lay the view out again first, so they see the text as it is.
  stale: bool,
  animating: bool,
  /// The last frame is drawn again because the hover moved under its layout: if it moves once
  /// more (a hover that moves what it hovers), it stays as it is until the pointer moves.
  rehovered: bool,
  /// The last frame is drawn again because its layout shifted from the one before
  /// ([Ui::shifted]); a shift again right after waits for an event.
  settled: bool,
  /// Something outside the frame asked for this one (an event, a redraw, a wake, a resize): a
  /// shift in it settles again, though the frame before was a settling one.
  asked: bool,
  /// The app heard an appearance: the first one reaches it even when it equals the default.
  told: bool,
  quit: bool,
  /// The press-twice hint ([crate::Main::set_warn_before_quitting]) while it shows.
  hint: Option<Hint>,
  /// The name the window's frame is kept under ([crate::Config::frame_autosave_name]).
  autosave: Option<&'static str>,
}

impl<A: App> Runtime<A> {
  pub fn new(app: A, size: Size, scale: f32, clock: Clock, clipboard: Box<dyn Clipboard>) -> Self {
    let waker = Waker::default();
    let mut ui = UiState::default();
    (ui.waker, ui.px) = (waker.clone(), Px::at(scale));
    ui.clipboard = clipboard;

    styled_defaults(&mut ui);
    // A window writes dates the user's way and opens web links; the harness writes ISO dates,
    // the same on every host, and opens nothing.
    if matches!(clock, Clock::Real(_)) {
      ui.set_environment_default(DateFormat::system());
      ui.set_environment_default(OpenUrl(|url| _ = OpenUrl::web(url).then(|| open::url(url))));
    }

    Self {
      app,
      size,
      scale,
      mouse: None,
      scene: Scene::default(),
      text: TextSystem::new(scale),
      images: Images::default(),
      ui,
      ui_times: [Duration::ZERO; 3],
      ui_passes: 0,
      clock,
      waker,
      dirty: true,
      stale: true,
      animating: false,
      rehovered: false,
      settled: false,
      asked: false,
      told: false,
      quit: false,
      hint: None,
      autosave: None,
    }
  }

  pub fn now(&self) -> Duration {
    self.clock.now()
  }

  /// Moves virtual time forward. Panics on a real clock.
  pub fn advance(&mut self, dt: Duration) {
    let Clock::Virtual(t) = &mut self.clock else { panic!("advance needs a virtual clock") };
    *t += dt;
  }

  pub fn waker(&self) -> &Waker {
    &self.waker
  }

  pub fn clipboard(&mut self) -> &mut dyn Clipboard {
    &mut *self.ui.clipboard
  }

  /// The pointer's cursor: the pressed or hovered element's, [Cursor::Hidden] while it is hidden
  /// until the mouse moves.
  pub fn cursor(&self) -> Cursor {
    self.ui.cursor()
  }

  /// Whether the pointer was hidden until the mouse moves since the last call: macOS hands that
  /// to AppKit (`setHiddenUntilMouseMoves`), which hides it outside the view too.
  pub fn take_pointer_hidden(&mut self) -> bool {
    std::mem::take(&mut self.ui.input.hid)
  }

  /// Whether a key typed into a text field hides the pointer until the mouse moves, as the OS's
  /// setting says (Windows' "Hide pointer while typing"); on by default.
  pub fn set_hide_pointer_while_typing(&mut self, on: bool) {
    self.ui.input.typing_shows = !on;
  }

  pub fn quit_requested(&self) -> bool {
    self.quit
  }

  pub fn redraw(&mut self) {
    self.ask(true);
    self.stale = true;
  }

  /// The OS took the pointer while a button was held (another window captured it): the press
  /// ends without a click. The platform then sends the button's [Event::MouseUp] as usual, which
  /// ends the app's drags.
  #[cfg_attr(
    all(target_os = "macos", not(test)),
    expect(dead_code, reason = "AppKit has no capture to lose")
  )]
  pub fn cancel_press(&mut self) {
    let cancelled = self.ui.cancel_press();
    self.ask(cancelled);
  }

  /// A frame asked for from outside the last one, when `yes`.
  fn ask(&mut self, yes: bool) {
    self.dirty |= yes;
    self.asked |= yes;
  }

  /// Whether a press at `p` moves the window ([crate::Ui::drags_window]): the platform then
  /// moves it (or zooms it on a double-click) instead of sending the press.
  pub fn drags_window(&self, p: Point) -> bool {
    drags_window(&self.ui.last, p)
  }

  /// The title bar over the content ([Ui::titlebar]), for a unified window
  /// ([crate::Config::unified]), as the platform has it now; a change asks for a frame.
  pub fn set_titlebar(&mut self, bar: Option<TitleBar>) {
    let changed = self.ui.titlebar != bar;
    self.ui.titlebar = bar;
    self.ask(changed);
  }

  pub fn titlebar(&self) -> Option<&TitleBar> {
    self.ui.titlebar.as_ref()
  }

  /// The tray icon the window is placed at, in points from its content's top-left corner
  /// ([Ui::tray_icon]), as the platform has it now; a change asks for a frame.
  pub fn set_tray_icon(&mut self, icon: Option<Rect>) {
    let changed = self.ui.tray_icon != icon;
    self.ui.tray_icon = icon;
    self.ask(changed);
  }

  /// Whether the last frame built a toolbar ([Ui::toolbar]): under a title bar, the platform
  /// gives the bar a toolbar's height (macOS an empty `NSToolbar`).
  pub fn toolbar(&self) -> bool {
    self.ui.toolbar
  }

  /// The file panel the app asked for ([Ui::file_dialog]), once: the platform shows it over the
  /// window after an event or a frame and sends the answer as [Event::FileDialog].
  pub fn take_file_dialog(&mut self) -> Option<FileDialog> {
    self.ui.file_dialog.take()
  }

  /// The system alerts the app asked for ([crate::Alert::show]), each by its id, once: the
  /// platform shows them over the window after an event or a frame and sends each answer as
  /// [Event::Alert].
  pub fn take_alerts(&mut self) -> Vec<(Id, Alert<usize>)> {
    std::mem::take(&mut self.ui.alerts)
  }

  /// The drag out of the window a press began ([Ui::draggable]), once: the platform runs it
  /// after the event, its image the element's rect of the last frame
  /// ([crate::cpu::Renderer::snapshot_rect]).
  pub fn take_drag(&mut self) -> Option<DragOut> {
    self.ui.drag.take()
  }

  /// Whether the app asked for the system's emoji picker ([Ui::character_palette]) with a field
  /// to type into focused, once: the platform shows it after an event or a frame.
  pub fn take_character_palette(&mut self) -> bool {
    std::mem::take(&mut self.ui.palette) && self.text_input().is_some()
  }

  /// The platform shows context menus itself ([Ui::context_menu]): the view asks for them
  /// ([Runtime::take_context_menu]) instead of drawing them.
  pub fn set_native_menus(&mut self, on: bool) {
    self.ui.native_menus = on;
  }

  /// Text fields check their spelling with the checker `make` makes, the OS's, at the first that
  /// checks ([Ui::spell_checking]); without it, as in the harness, with none.
  pub fn set_spell_checker(&mut self, make: Make) {
    self.ui.spell_os = Some(make);
  }

  /// The context menu the view asked for, once: its element, the point in the window and the
  /// menu. The platform shows it after an event or a frame and sends the answer as
  /// [Event::Menu].
  pub fn take_context_menu(&mut self) -> Option<(Id, Point, crate::Menu<usize>)> {
    self.ui.context_menu.take()
  }

  /// The content size the app asked the window for ([Ui::set_window_size]), once: the platform
  /// resizes the window to it after an event or a frame, then reports the new size by
  /// [Runtime::resize] as it does for any.
  pub fn take_resize(&mut self) -> Option<Size> {
    self.ui.resize.take()
  }

  pub fn resize(&mut self, size: Size, scale: f32) {
    if size == self.size && scale == self.scale {
      return;
    }

    (self.size, self.scale, self.ui.px) = (size, scale, Px::at(scale));
    self.text.set_scale(scale);
    // The tree is laid out again before the next key: its bindings may follow the size.
    self.redraw();
  }

  /// Feeds one event to the app, routed through the last frame's tree first; returns whether
  /// it was used or, for the pointer, changed what the view shows. Either redraws, as does a
  /// focus moved by it. A key that only moved the focus is unused: the platform's text input
  /// still gets it (an app focusing a search field on the first letter typed). A click runs
  /// the view once at once, without drawing, so the app sees it before the next frame is
  /// built; so does a key, text or command for the focused element (see [crate::keys] for
  /// their order). An action of assistive technology ([Event::A11y]) returns whether it was
  /// taken, not refused.
  pub fn event(&mut self, ev: Event) -> bool {
    if let Event::Appearance(a) = ev {
      return self.appearance(a);
    }

    if let Event::A11y { id, role, action } = ev {
      return self.act(id, role, action);
    }

    if let Event::Window(s) = ev {
      return self.told(s);
    }

    // The app's alone: used, it redraws, the question it asks showing.
    if ev == Event::CloseRequest {
      let used = self.app_event(&ev);
      self.ask(used);
      self.stale |= used;
      return used;
    }

    let keys = matches!(ev, Event::KeyDown(_) | Event::Text(_) | Event::Command(_) | Event::Ime(_));
    let keys =
      keys || matches!(ev, Event::Modifier { .. } | Event::Menu { .. } | Event::Alert { .. });
    if keys {
      self.take_wake();
      self.fresh();
    }

    let focus = self.ui.focus();
    let used = match ev {
      Event::KeyDown(k) => self.key_down(k),
      // A context menu's answer: the element it is for, then the app; the menu is closed
      // whether or not the element is there to take it.
      Event::Menu { on, .. } => {
        self.ui.close_menu(on);
        self.deliver(on, ev.clone()) || self.app_event(&ev)
      }
      // A system alert's answer: the alert it is for, no longer up, then the app.
      Event::Alert { on, .. } => {
        self.ui.alerts_up.retain(|&id| id != on);
        self.deliver(on, ev.clone()) || self.app_event(&ev)
      }
      Event::Text(_) | Event::Command(_) | Event::Ime(_) | Event::Modifier { .. } => self.typed(ev),
      ev => self.pointer(ev),
    };

    let changed = used | (self.ui.focus() != focus);
    self.ask(changed);
    self.stale |= changed;
    if keys { used } else { changed }
  }

  /// A new appearance: the theme follows (unless the app set one) and the app hears of it;
  /// redraws when it is the first or differs from the last.
  fn appearance(&mut self, a: Appearance) -> bool {
    if self.told && a == self.ui.appearance() {
      return false;
    }

    self.told = true;
    self.ui.set_appearance(a);
    self.app_event(&Event::Appearance(a));
    self.redraw();
    true
  }

  /// The window's new state, as the OS tells it: the app hears of it and it redraws when the app
  /// used it or the view read the state; nothing when it is the one told last.
  fn told(&mut self, s: WindowState) -> bool {
    if !self.ui.window.told(s) {
      return false;
    }

    if let Some(name) = self.autosave {
      frame_autosave::told(name, s, self.scale);
    }

    let used = self.app_event(&Event::Window(s)) | self.ui.window.read.get();
    self.ask(used);
    self.stale |= used;
    used
  }

  /// Asks the window for `c` from outside it ([crate::Window]), as the app asks from inside
  /// ([Ui::window]); a hint shows from now on, drawn by the runtime over the view.
  pub fn control(&mut self, c: Control) {
    match c {
      Control::Hint(text, shows) => {
        let now = self.clock.now();
        self.hint = Some(Hint { text, from: now, until: now + shows, said: false });
        self.redraw();
      }

      Control::Frame(at, size, zoomed, scale) => {
        self.ui.resize = Some(size);
        self.ui.window.ask(Control::Place(at, scale));
        if zoomed {
          self.ui.window.ask(Control::Zoom);
        }
      }

      Control::Autosave(name) => {
        self.autosave = Some(name);
        frame_autosave::began(name, self.ui.window.state, self.scale);
      }

      c => self.ui.window.ask(c),
    }
  }

  /// What the app asked of its window since the last call ([Ui::window]), in order, for the
  /// platform to do after an event or a frame, outside the runtime's borrow; a title shows in a
  /// unified window's title bar as the platform reads it back ([Runtime::set_titlebar]).
  pub fn take_controls(&mut self) -> Vec<Control> {
    std::mem::take(&mut self.ui.window.asked)
  }

  /// The window as the OS last told it ([Event::Window]).
  pub fn window_state(&self) -> WindowState {
    self.ui.window.state
  }

  /// An action of assistive technology on `id`, through the input paths, so it runs what a
  /// click or a key runs: a press is a left click at the centre of its node, the pointer and
  /// the hover left as they are; an increment or a decrement the Right or Left arrow delivered
  /// to it; focus moves to it and its scroll areas show it (scrolling to it does only that); a
  /// field's new text is delivered to it. The app hears it after. Refused (false) when the
  /// last frame, laid out again if an event changed it, has no node `id` that takes it
  /// ([crate::ui::A11yNode::can]): one behind a modal dialog has none.
  fn act(&mut self, id: Id, role: Role, action: Action) -> bool {
    self.take_wake();
    self.fresh();
    let tree = self.ui.a11y_tree();
    let node = tree.nodes.iter().find(|n| n.id == id && n.props.role == role);
    let Some((r, scroll)) = node.filter(|n| n.can(&action)).map(|n| (n.rect, n.scroll)) else {
      return false;
    };

    match &action {
      Action::Press | Action::ToggleSelection => {
        let at = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        let mods = if action == Action::Press { Modifiers::empty() } else { CMD };
        self.ui.input.click = Some(Click { mods, ..self.ui.input.click_at(id, at) });
        self.pass();
      }

      // Escape to the focus, which a modal dialog keeps inside it.
      Action::Cancel => {
        let (key, code) = (Key::Named(NamedKey::Escape), Code::Escape);
        let k = KeyEvent { key, text: None, code, mods: Modifiers::empty(), repeat: false };
        self.deliver(self.ui.focus().unwrap_or(id), Event::KeyDown(k));
      }

      Action::Increment | Action::Decrement => {
        let to = if action == Action::Increment { Move::Right } else { Move::Left };
        self.deliver(id, Event::Command(Command::Move(to, Extent::Caret)));
      }
      Action::Focus => {
        self.ui.set_focus(Some(id));
        self.ui.reveal_in_scrolls(id);
      }
      Action::ScrollToVisible => self.ui.reveal_in_scrolls(id),

      // A menu's list scrolls for it.
      &Action::ScrollBy(x, y) => {
        self.ui.scroll_by_points(scroll.map_or(id, |s| s.id), [x.into(), y.into()]);
      }
      Action::SetValue(_) | Action::SetSelection(_) => {
        _ = self.deliver(id, Event::A11y { id, role, action: action.clone() })
      }
    }

    self.app_event(&Event::A11y { id, role, action });
    self.ui.input.click = None;
    self.redraw();
    true
  }

  /// Lays the view out again, without painting, when an event changed it since the last
  /// frame: keys and input methods then see the text and lines as they are.
  fn fresh(&mut self) {
    if !self.stale {
      return;
    }

    self.stale = false;
    let (size, scale, now) = (self.size, self.scale, self.clock.now());
    let mut ui = Ui::new(std::mem::take(&mut self.ui), size, self.mouse, now);
    run_view(&mut self.app, &mut self.text, &mut self.images, &mut ui);
    ui.layout(&mut Sys { text: &mut self.text, images: &self.images, scale }, scale);
    self.ui = ui.finish();
  }

  /// The focused text field as an input method sees it: its text, selection, marked text and
  /// where they are; `None` unless an editable field that takes input methods has focus (not a
  /// password). Lays the view out again first when an event changed it.
  pub fn text_input(&mut self) -> Option<TextInput<'_>> {
    self.fresh();
    self.ui.text_input()
  }

  /// The pointer follows the mouse's events; a scroll or pinch carries its own position and
  /// may come after the pointer left (macOS momentum goes on to the view it started in).
  fn pointer(&mut self, ev: Event) -> bool {
    let ev = self.ui.secondary(ev);
    // The pointer hidden until the mouse moves shows at a move (a window's move to where the
    // pointer already is is none), a press or the pointer leaving.
    let shows = match ev {
      Event::MouseMove { pos, .. } => self.mouse != Some(pos),
      Event::MouseDown { .. } | Event::MouseExit | Event::DragOver { .. } => true,
      _ => false,
    };

    self.ui.input.hidden &= !shows;
    match ev {
      Event::MouseMove { pos, .. } | Event::MouseDown { pos, .. } | Event::MouseUp { pos, .. } => {
        self.mouse = Some(pos)
      }
      Event::DragOver { pos, .. } | Event::Drop { pos, .. } => self.mouse = Some(pos),
      Event::MouseExit | Event::DragExit => self.mouse = None,
      _ => {}
    }

    let changed = self.ui.pointer(&ev, self.clock.now());
    let used = self.app_event(&ev);
    if self.ui.input.click.is_some() {
      self.pass();
      self.ui.input.click = None;
    }

    used | changed
  }

  /// Bindings from the focused element up, then the app's; then the key itself, to the
  /// focused element and the app.
  fn key_down(&mut self, k: KeyEvent) -> bool {
    // A recorder recording or a dialog open takes the keys before any binding; what a dialog
    // leaves goes to its focus's own bindings, then to the text input for it, never further.
    let os = self.ui.os;
    if let Some(id) = self.ui.grab.filter(|&g| self.ui.focus() == Some(g)) {
      if self.deliver(id, Event::KeyDown(k)) {
        return true;
      }

      if self.ui.modal {
        let own = self.ui.last.find(id).and_then(|i| self.ui.last.keymap(i));
        let cmd = own.and_then(|m| os.lookup(m, &k));
        return cmd.is_some_and(|cmd| self.deliver(id, Event::Command(cmd)));
      }
    }

    let mut at = self.ui.focus().and_then(|id| self.ui.last.find(id));
    while let Some(i) = at {
      let n = &self.ui.last.nodes[i as usize];
      let (id, parent) = (n.id, n.parent);
      if let Some(cmd) = self.ui.last.keymap(i).and_then(|m| os.lookup(m, &k))
        && self.deliver(id, Event::Command(cmd))
      {
        return true;
      }
      at = (i != 0).then_some(parent);
    }

    if let Some(cmd) = os.lookup(self.app.keymap(), &k)
      && self.app_event(&Event::Command(cmd))
    {
      return true;
    }
    if let Some(id) = self.ui.focus()
      && self.deliver(id, Event::KeyDown(k))
    {
      return true;
    }
    self.app_event(&Event::KeyDown(k))
  }

  /// Text, a command, an input method's event or a modifier key: the focused element (a command
  /// it didn't use then the elements above it that bind it, as its key would reach them: the
  /// menu bar's Copy), the app, then Tab and Shift-Tab move focus.
  fn typed(&mut self, ev: Event) -> bool {
    let focus = self.ui.focus();
    if let Some(id) = focus
      && self.deliver(id, ev.clone())
    {
      return true;
    }

    // Nothing under a dialog hears what its focus left.
    if self.ui.modal && self.ui.grab.is_some_and(|g| focus == Some(g)) {
      return false;
    }

    if let Event::Command(cmd) = ev {
      for id in self.binding(cmd).into_iter().filter(|&id| Some(id) != focus) {
        if self.deliver(id, ev.clone()) {
          return true;
        }
      }
    }

    if self.app_event(&ev) {
      return true;
    }

    match ev {
      Event::Command(Command::InsertTab) => self.ui.focus_next(FocusDirection::Next),
      Event::Command(Command::InsertBacktab) => self.ui.focus_next(FocusDirection::Previous),
      _ => false,
    }
  }

  /// Whether a command chosen in the menu bar (Edit's Copy) has someone to run it: the focused
  /// element or one above it binds it, or the app does ([App::keymap]). Lays the view out again
  /// first when an event changed it.
  pub fn can(&mut self, cmd: Command) -> bool {
    self.fresh();
    !self.binding(cmd).is_empty() || self.app.keymap().iter().any(|b| b.command == cmd)
  }

  /// The elements from the focused one up whose bindings run `cmd`, nearest first.
  fn binding(&self, cmd: Command) -> Vec<Id> {
    let (mut out, mut at) = (Vec::new(), self.ui.focus().and_then(|id| self.ui.last.find(id)));
    while let Some(i) = at {
      let n = &self.ui.last.nodes[i as usize];
      if self.ui.last.keymap(i).is_some_and(|m| m.iter().any(|b| b.command == cmd)) {
        out.push(n.id);
      }

      at = (i != 0).then_some(n.parent);
    }

    out
  }

  fn app_event(&mut self, ev: &Event) -> bool {
    let mut cx = Cx {
      size: self.size,
      scale: self.scale,
      mouse: self.mouse,
      now: self.clock.now(),
      waker: &self.waker,
      quit: &mut self.quit,
      redraw: false,
      ui: &mut self.ui,
    };
    let used = self.app.event(&mut cx, ev);
    let redraw = cx.redraw;
    self.ask(redraw);
    self.stale |= redraw;
    used
  }

  /// Runs the view to deliver `ev` to `id`; returns whether the view used it. One that read it
  /// and gave it back (Enter, Escape in a field) may have changed what it shows: that redraws.
  fn deliver(&mut self, id: Id, ev: Event) -> bool {
    self.ui.deliver(id, ev);
    self.pass();
    let (used, seen) = self.ui.delivered();
    self.ask(seen);
    self.stale |= seen;
    used
  }

  /// A wake from another thread asks for a frame, and lays the view out again before the next
  /// key: what the view shows and binds may follow the work it woke for.
  fn take_wake(&mut self) {
    let woken = self.waker.take();
    self.ask(woken);
    self.stale |= woken;
  }

  /// Runs the view once to deliver input, without layout or drawing.
  fn pass(&mut self) {
    let mut ui = Ui::new(std::mem::take(&mut self.ui), self.size, self.mouse, self.clock.now());
    ui.pass = true;
    run_view(&mut self.app, &mut self.text, &mut self.images, &mut ui);
    self.ui = ui.discard();
  }

  /// Whether the next display refresh should draw: an event changed something, an animation
  /// runs, a timer is due or a waker fired.
  pub fn needs_frame(&mut self) -> bool {
    self.take_wake();
    self.dirty || self.animating || self.ui.next_due().is_some_and(|d| self.clock.now() >= d)
  }

  /// Time until the next timer, for a window to sleep until then.
  pub fn due_in(&self) -> Option<Duration> {
    self.ui.next_due().map(|d| d.saturating_sub(self.clock.now()))
  }

  /// Builds the scene from the app (its view laid out and painted, then its paint); the caller
  /// syncs `text` glyphs and `images` to the renderer and draws `scene`. When the hover under
  /// the new layout differs from the one the view saw (the layout moved, content scrolled),
  /// the view runs once more, so hover is never a frame behind; so it does, on the new
  /// layout, when a virtual list shows more than the rows it built (its viewport grew). When
  /// an overlay opened or closed or the window resized ([Ui::shifted]), the next refresh draws
  /// once more, so what the view read from the last frame (a trigger's open look) catches up;
  /// so it does when glyphs were dropped (a full atlas): returns whether this frame must be.
  pub fn frame(&mut self) -> bool {
    self.scene.clear();
    let (size, scale, now) = (self.size, self.scale, self.clock.now());
    // The view asks again for the timers it still needs, and reads the window's state again.
    self.ui.due = None;
    self.ui.window.read.set(false);
    if self.ui.after.is_some_and(|d| d <= now) {
      self.ui.after = None;
    }

    // A flash that ended asks for no more frames, nor does a hint gone.
    if self.ui.input.flash.is_some_and(|(_, until)| until <= now) {
      self.ui.input.flash = None;
    }

    if self.hint.as_ref().is_some_and(|h| h.until <= now) {
      self.hint = None;
    }

    self.ui.tick(now);
    let (mut view, mut layout) = (Duration::ZERO, Duration::ZERO);
    let mut passes = 0;
    let (ui, moved) = loop {
      passes += 1;
      let t0 = Instant::now();
      let mut ui = Ui::new(std::mem::take(&mut self.ui), size, self.mouse, now);
      run_view(&mut self.app, &mut self.text, &mut self.images, &mut ui);
      if let Some(h) = &self.hint {
        h.show(&mut ui);
      }

      let t1 = Instant::now();
      ui.layout(&mut Sys { text: &mut self.text, images: &self.images, scale }, scale);
      let moved = ui.rehover();

      // Content built in part shows what it didn't build: again, on this layout's viewports.
      let short = ui.partial_short();
      (view, layout) = (view + (t1 - t0), layout + t1.elapsed());
      if !(short && passes < 3 || moved && passes < 2) {
        break (ui, moved);
      }

      self.ui = if short { ui.relayout() } else { ui.discard() };
    };

    // Read out with the first frame that shows it.
    if let Some(h) = &mut self.hint {
      h.said = true;
    }

    let shifted = ui.shifted();
    let t2 = Instant::now();
    self.stale = false;
    let mut f = Frame {
      size,
      scale,
      mouse: self.mouse,
      now,
      scene: &mut self.scene,
      text: &mut self.text,
      images: &mut self.images,
      animate: false,
    };
    self.ui = ui.paint(&mut f);
    self.ui_times = [view, layout, t2.elapsed()];
    self.ui_passes = passes;
    let count = self.ui.stats.count + 1;
    self.ui.stats = FrameStats { view, layout, paint: self.ui_times[2], passes, count };

    // In a layer of its own, so the app's paint covers the view's text too (a layer draws its
    // glyphs over its quads).
    f.layer();
    self.app.paint(&mut f);
    self.animating = f.animate || self.ui.animating || !self.ui.input.moving.is_empty();

    // Glyphs dropped, the hover moved again, or an overlay opened or closed or the window
    // resized, so what the view read from the last frame is behind: draw once more, but not
    // over and over.
    let again = moved && !self.rehovered;
    self.rehovered = again;
    let settle = shifted && (!self.settled || self.asked);
    self.settled = settle;
    self.asked = false;
    self.ui.sweep_images(&mut self.images);
    let glyphs = self.text.end_frame();
    self.dirty = glyphs || again || settle;
    glyphs
  }
}

/// How long the quit hint takes to fade in, and out.
const HINT_FADE: Duration = Duration::from_millis(150);

/// The quit hint over the view ([Control::Hint]): its text, when it came and goes on the
/// runtime's clock, and whether assistive technology heard it.
struct Hint {
  text: String,
  from: Duration,
  until: Duration,
  said: bool,
}

impl Hint {
  /// The theme's popup box as a pill of text in the middle of the window, fading in and out,
  /// over everything and taking no input, as Chrome's "Press ⌘Q again to quit"; announced as
  /// it first shows.
  fn show(&self, ui: &mut Ui) {
    let now = ui.now();
    let part = |d: Duration| (d.as_secs_f32() / HINT_FADE.as_secs_f32()).min(1.0);
    let opacity = part(now.saturating_sub(self.from)).min(part(self.until.saturating_sub(now)));
    match opacity < 1.0 {
      true => ui.request_frame(),
      false => ui.request_frame_in(self.until.saturating_sub(now + HINT_FADE)),
    }

    if !self.said {
      AccessibilityNotification::Announcement(self.text.clone()).post(ui);
    }

    let (t, size) = (ui.theme(), ui.size());
    let pill = t.popup().pad_xy(20.0, 12.0).radius(20.0).opacity(opacity);
    let (x, y) = (size.w / 2.0, size.h / 2.0);
    let at = Float::window().anchor(UnitPoint::CENTER).offset(x, y).z(HINT_Z);
    let ui = ui.with_id(Id::of("nimbo.quit-hint")).allows_hit_testing(false).float(at);
    ui.row(pill, |ui| ui.text(&self.text, t.label()));
  }
}

/// The hint's place among overlays: over the tooltips and the menus.
const HINT_Z: i32 = 3000;

/// The window's looks, System Settings': what the core and the headless widgets don't name.
fn styled_defaults(ui: &mut UiState) {
  ui.set_environment_default::<&dyn ButtonStyle>(&BorderedButtonStyle);
  ui.set_environment_default::<&dyn ToggleStyle>(&SwitchToggleStyle);
  ui.set_environment_default::<&dyn DisclosureGroupStyle>(&AutomaticDisclosureGroupStyle);
  ui.set_environment_default::<&dyn SliderStyle>(&LinearSliderStyle);
  ui.set_environment_default::<&dyn TextFieldStyle>(&RoundedBorderTextFieldStyle);
  ui.set_environment_default::<&dyn PickerStyle>(&MenuPickerStyle);
  ui.set_environment_default::<&dyn ListStyle>(&InsetListStyle);
  ui.set_environment_default::<&dyn MenuStyle>(&DefaultMenuStyle);
  ui.set_environment_default::<&dyn HelpStyle>(&TooltipHelpStyle);
  ui.set_environment_default::<&dyn DatePickerStyle>(&StepperFieldDatePickerStyle);
  // The edit menu drawn where the platform shows none (the harness), in the window's menu style.
  ui.set_environment_default(DrawnEditMenu(|ui, id, at, m| ui.drawn_context_menu(id, at, || m)));
}

/// Runs `app`'s view on `ui`, lending it the text system for [Ui::measure] and the images for
/// [Ui::rgba_image] (moved in and back: an empty one holds its place, which allocates nothing);
/// then shows the tooltips it asked for ([Ui::help]), in the window's help style, and puts the
/// theme's focus ring.
fn run_view<'a, A: App>(
  app: &'a mut A,
  text: &mut TextSystem,
  images: &mut Images,
  ui: &mut Ui<'a>,
) {
  let scale = text.scale();
  ui.text = Some(std::mem::replace(text, TextSystem::new(scale)));
  std::mem::swap(images, &mut ui.images);
  app.view(ui);
  // Taken in every build: taking them gives assistive technology their descriptions.
  let tips = ui.take_tooltips();
  for (id, tip) in tips {
    ui.tooltip(id, &tip);
  }

  // The theme's focus ring, as the view left the theme.
  ui.set_default_focus_ring(ui.theme().focus_ring());
  std::mem::swap(images, &mut ui.images);
  if let Some(t) = ui.text.take() {
    *text = t;
  }
}

#[cfg(test)]
mod tests {
  use std::sync::mpsc;

  use super::*;
  use crate::clipboard::MemClipboard;
  use crate::harness::mac_titlebar;
  use crate::keys::{CMD, Key, Shortcut};
  use crate::scene::Rect;
  use crate::ui::{Float, Kind, Style, TextStyle, Theme, Transition, grow, px};
  use crate::{Code, Harness, Modifiers};

  #[derive(Default)]
  struct Probe {
    events: usize,
    paints: usize,
    animate: bool,
  }

  impl App for Probe {
    fn event(&mut self, cx: &mut Cx, ev: &Event) -> bool {
      self.events += 1;
      if let Event::KeyDown(k) = ev
        && k.is(Shortcut::char('c'))
      {
        cx.clipboard().write("copied".into());
      }
      if let Event::KeyDown(k) = ev
        && k.is(Shortcut::char('h'))
      {
        cx.hide_pointer_until_mouse_moves();
      }
      matches!(ev, Event::KeyDown { .. })
    }

    fn paint(&mut self, f: &mut Frame) {
      self.paints += 1;
      f.rect(Rect::new(0.0, 0.0, 1.0, 1.0), [1.0; 4], 0.0);
      if self.animate {
        f.animate();
      }
    }
  }

  fn runtime() -> Runtime<Probe> {
    let clock = Clock::Virtual(Duration::ZERO);
    let clipboard = Box::new(MemClipboard::default());
    Runtime::new(Probe::default(), Size::new(100.0, 100.0), 1.0, clock, clipboard)
  }

  #[test]
  fn redraws_only_when_needed() {
    let mut rt = runtime();
    assert!(rt.needs_frame());
    rt.frame();
    assert!(!rt.needs_frame());

    assert!(!rt.event(Event::MouseMove { pos: Point::new(5.0, 5.0), mods: Modifiers::empty() }));
    assert_eq!(rt.mouse, Some(Point::new(5.0, 5.0)));
    assert!(!rt.needs_frame());

    let key = KeyEvent {
      key: Key::Char('c'),
      text: None,
      code: Code::KeyC,
      mods: Modifiers::empty(),
      repeat: false,
    };
    assert!(rt.event(Event::KeyDown(key)));
    assert!(rt.needs_frame());
    rt.frame();
    assert_eq!(rt.clipboard().read().as_deref(), Some("copied"));
    assert_eq!(rt.scene.counts().quads, 1);

    rt.event(Event::MouseExit);
    assert_eq!(rt.mouse, None);

    // Momentum scrolling after the pointer left leaves it out.
    let (pos, delta) = (Point::new(5.0, 5.0), Point::new(0.0, 3.0));
    let momentum = Phase::Changed;
    let (precise, phase, mods) = (true, Phase::None, Modifiers::empty());
    rt.event(Event::Scroll { pos, delta, precise, phase, momentum, mods });
    assert_eq!(rt.mouse, None);
  }

  #[test]
  fn waker_and_animation() {
    let mut rt = runtime();
    rt.frame();
    let waker = rt.waker().clone();
    std::thread::spawn(move || waker.wake()).join().unwrap();
    assert!(rt.needs_frame());
    rt.frame();
    assert!(!rt.needs_frame());

    rt.app.animate = true;
    rt.redraw();
    rt.frame();
    assert!(rt.needs_frame());
    assert_eq!(rt.app.paints, 3);
  }

  #[test]
  fn the_view_sees_the_last_frames_cost() {
    #[derive(Default)]
    struct Meter(Vec<u64>);
    impl App for Meter {
      fn view(&mut self, ui: &mut Ui) {
        self.0.push(ui.last_frame().count);
        ui.el(Style::new().w(px(10.0)).h(px(10.0)));
      }
    }
    let clock = Clock::Virtual(Duration::ZERO);
    let size = Size::new(100.0, 100.0);
    let mut rt =
      Runtime::new(Meter::default(), size, 1.0, clock, Box::new(MemClipboard::default()));
    for _ in 0..3 {
      rt.redraw();
      rt.frame();
    }

    assert_eq!(rt.app.0, [0, 1, 2]);
    let st = rt.ui.stats;
    assert_eq!((st.count, st.passes), (3, 1));
    assert_eq!(st.total(), rt.ui_times.iter().sum());
  }

  /// Builds an overlay while `open`, and records whether the last frame laid it out.
  #[derive(Default)]
  struct Pop {
    open: bool,
    seen: Vec<bool>,
  }

  impl App for Pop {
    fn view(&mut self, ui: &mut Ui) {
      self.seen.push(ui.rect(crate::Id::of("pop")).is_some());
      if self.open {
        let s = Style::new().w(px(10.0)).h(px(10.0));
        ui.id("pop").float(Float::window()).el(s);
      }
    }
  }

  #[test]
  fn an_overlay_closing_or_a_resize_draws_once_more() {
    let clock = Clock::Virtual(Duration::ZERO);
    let size = Size::new(100.0, 100.0);
    let mut rt = Runtime::new(Pop::default(), size, 1.0, clock, Box::new(MemClipboard::default()));
    rt.frame();
    assert!(!rt.needs_frame());

    // Opened, then closed: the frame after each sees the last one's overlay, so one more
    // follows, which sees it as it is; then nothing.
    for open in [true, false] {
      rt.app.open = open;
      rt.redraw();
      rt.frame();
      assert!(rt.needs_frame(), "open {open}");
      rt.frame();
      assert!(!rt.needs_frame(), "open {open}");
      assert_eq!(rt.app.seen.last(), Some(&open));
    }

    rt.resize(Size::new(120.0, 100.0), 1.0);
    rt.frame();
    assert!(rt.needs_frame(), "resized");
    rt.frame();
    assert!(!rt.needs_frame());

    // Opened and closed again before the settling frame: the closing frame settles too.
    for open in [true, false] {
      rt.app.open = open;
      rt.redraw();
      rt.frame();
    }

    assert!(rt.needs_frame(), "the closing frame read the open one");
    rt.frame();
    assert!(!rt.needs_frame());
    assert_eq!(rt.app.seen.last(), Some(&false));
  }

  /// An app's own theme: the default dark one with its own ground and accent.
  const MINE: Theme =
    Theme { bg: crate::rgb(0x203040), accent: crate::rgb(0xe06c75), ..Theme::PLATES_DARK };

  /// Draws its ground in the theme's background, optionally over its own theme.
  #[derive(Default)]
  struct Themed {
    pin: bool,
    seen: Vec<(ColorScheme, crate::Color)>,
  }

  impl App for Themed {
    fn view(&mut self, ui: &mut Ui) {
      match self.pin {
        true => ui.set_theme(MINE),
        false => ui.follow_system(),
      }

      let t = ui.theme();
      self.seen.push((t.scheme, t.accent));
      ui.el(Style::new().w(grow()).h(grow()).bg(t.bg));
    }
  }

  /// The app hides the pointer until the mouse moves: hidden whatever the OS's setting for
  /// typing, handed to the platform once, shown again by a move elsewhere, a press or the
  /// pointer leaving.
  #[test]
  fn a_hidden_pointer_shows_at_a_move_a_press_or_leaving() {
    let mut rt = runtime();
    let at = |x| Point::new(x, 10.0);
    let mods = Modifiers::empty();
    rt.event(Event::MouseMove { pos: at(10.0), mods });
    rt.set_hide_pointer_while_typing(false);
    let key = KeyEvent { key: Key::Char('h'), text: None, code: Code::KeyH, mods, repeat: false };
    let hide = |rt: &mut Runtime<Probe>| {
      rt.event(Event::KeyDown(key));
      assert_eq!(rt.cursor(), Cursor::Hidden);
    };

    hide(&mut rt);
    assert!(rt.take_pointer_hidden() && !rt.take_pointer_hidden(), "handed over once");
    rt.event(Event::MouseMove { pos: at(10.0), mods });
    assert_eq!(rt.cursor(), Cursor::Hidden, "a move to where it is");
    rt.event(Event::MouseMove { pos: at(11.0), mods });
    assert_eq!(rt.cursor(), Cursor::Arrow);

    hide(&mut rt);
    let (button, clicks) = (MouseButton::Left, 1);
    rt.event(Event::MouseDown { pos: at(11.0), button, clicks, mods });
    assert_eq!(rt.cursor(), Cursor::Arrow, "a press");
    rt.event(Event::MouseUp { pos: at(11.0), button, mods });

    hide(&mut rt);
    rt.event(Event::MouseExit);
    assert_eq!(rt.cursor(), Cursor::Arrow, "left");
  }

  #[test]
  fn the_theme_follows_the_appearance_in_the_same_frame() {
    let mut h = crate::Harness::new(Themed::default(), Size::new(40.0, 40.0), 1.0);
    let ground = |h: &mut crate::Harness<Themed>| h.render().pixel(20.0, 20.0);
    let px = |c: crate::Color| c.map(|v| (v * 255.0).round() as u8);
    assert_eq!(ground(&mut h), px(Theme::PLATES_DARK.bg));

    // The OS turns light: the next frame is light, from the view up.
    assert!(h.event(Event::Appearance(Appearance::LIGHT)));
    assert!(h.needs_frame());
    assert_eq!(ground(&mut h), px(Theme::PLATES_LIGHT.bg));
    assert_eq!(h.app().seen.last(), Some(&(ColorScheme::Light, Theme::PLATES_LIGHT.accent)));

    // The same again is nothing new; an accent comes with it.
    assert!(!h.event(Event::Appearance(Appearance::LIGHT)));
    let red = crate::rgb(0xff3b30);
    h.event(Event::Appearance(Appearance { accent: Some(red), ..Appearance::DARK }));
    assert_eq!(ground(&mut h), px(Theme::PLATES_DARK.bg));
    assert_eq!(h.app().seen.last(), Some(&(ColorScheme::Dark, red)));

    // The app's own theme draws, and stays over the OS's appearance.
    h.app_mut().pin = true;
    h.event(Event::Appearance(Appearance::LIGHT));
    assert_eq!(ground(&mut h), px(MINE.bg));
    assert_eq!(h.app().seen.last(), Some(&(ColorScheme::Dark, MINE.accent)));
    assert_eq!(h.rt.ui.appearance(), Appearance::LIGHT);
  }

  /// A change of the system the app shows redraws; one it ignores doesn't.
  #[test]
  fn a_system_change_redraws_when_used() {
    use crate::system::Change;

    #[derive(Default)]
    struct Lid(u32);
    impl App for Lid {
      fn event(&mut self, _: &mut Cx, ev: &Event) -> bool {
        let lid = matches!(ev, Event::System(Change::Lid));
        self.0 += lid as u32;
        lid
      }
    }

    let mut h = crate::Harness::new(Lid::default(), Size::new(40.0, 40.0), 1.0);
    h.frame();
    assert!(h.event(Event::System(Change::Lid)));
    assert!(h.needs_frame());
    h.frame();
    assert!(!h.event(Event::System(Change::AudioInputs)));
    assert!(!h.needs_frame());
    assert_eq!(h.app().0, 1);
  }

  #[test]
  fn paint_covers_the_view() {
    /// White text from the view under a black box from paint.
    struct Over;
    impl App for Over {
      fn view(&mut self, ui: &mut Ui) {
        ui.text("Hello", TextStyle::new(crate::Font::ui(20.0), [1.0; 4]));
      }

      fn paint(&mut self, f: &mut Frame) {
        f.rect(Rect::new(0.0, 0.0, 80.0, 40.0), [0.0, 0.0, 0.0, 1.0], 0.0);
      }
    }

    let mut h = crate::Harness::new(Over, Size::new(80.0, 40.0), 1.0);
    let img = h.render();
    assert!(h.rt.ui.last.nodes.len() > 1, "the view built its text");
    for y in 0..40 {
      for x in 0..80 {
        assert_eq!(img.pixel(x as f32, y as f32), [0, 0, 0, 255], "at {x},{y}");
      }
    }
  }

  /// The window's state the OS tells reaches the app once per change, and redraws only a view
  /// that read it.
  #[test]
  fn the_window_state_redraws_who_reads_it() {
    /// A view that reads the window's state or not, and the states its app heard.
    struct Reads(bool, usize);
    impl App for Reads {
      fn event(&mut self, _: &mut Cx, ev: &Event) -> bool {
        self.1 += matches!(ev, Event::Window(_)) as usize;
        false
      }

      fn view(&mut self, ui: &mut Ui) {
        if self.0 {
          ui.window().state();
        }
      }
    }

    for read in [false, true] {
      let mut h = Harness::new(Reads(read, 0), Size::new(100.0, 100.0), 1.0);
      let mut s = h.window().0;
      s.position = Some(Point::new(5.0, 5.0));
      assert_eq!((h.event(Event::Window(s)), h.needs_frame()), (read, read));
      h.frame();
      assert!(!h.event(Event::Window(s)), "a repeat");
      assert_eq!((h.app().1, h.window().0.position), (1, s.position));
    }
  }

  /// A title the app asks for, from the view or from outside it, shows in a unified window's
  /// title bar as the platform reads it back.
  #[test]
  fn a_title_reaches_the_title_bar() {
    /// A view that asks for its title, unless it is empty.
    struct Titled(&'static str);
    impl App for Titled {
      fn view(&mut self, ui: &mut Ui) {
        if !self.0.is_empty() {
          ui.window().set_title(self.0);
        }
      }
    }

    let mut h = Harness::new(Titled("Notes"), Size::new(200.0, 100.0), 1.0);
    h.set_titlebar(Some(mac_titlebar("", false)));
    h.frame();
    let title = |h: &Harness<Titled>| h.rt.titlebar().map(|b| b.title.clone());
    assert_eq!((h.window().1, title(&h)), ("Notes", Some("Notes".into())));

    h.app_mut().0 = "";
    h.rt.control(Control::Title("Drafts".into()));
    h.frame();
    assert_eq!(title(&h).as_deref(), Some("Drafts"));
  }

  #[test]
  fn the_app_asks_for_its_window_size() {
    /// A window whose height follows a page, as a preferences window's does.
    struct Tall(f32);
    impl App for Tall {
      fn view(&mut self, ui: &mut Ui) {
        ui.set_window_size(100.0, self.0);
        ui.el(Style::new().w(grow()).h(grow()));
      }
    }
    let mut h = crate::Harness::new(Tall(100.0), Size::new(100.0, 100.0), 1.0);
    h.frame();
    assert_eq!((h.rt.size, h.rt.take_resize()), (Size::new(100.0, 100.0), None));

    // Another page: the frame is built at the new size.
    h.app_mut().0 = 60.0;
    h.redraw();
    h.frame();
    assert_eq!(h.rt.size, Size::new(100.0, 60.0));
    assert_eq!(h.rt.ui.last.nodes[1].rect.h, 60.0);

    // Asked every frame, the same size is nothing new: a size the user set stays.
    h.rt.resize(Size::new(200.0, 80.0), 1.0);
    h.frame();
    assert_eq!((h.rt.size, h.rt.take_resize()), (Size::new(200.0, 80.0), None));

    // From an event handler too.
    let cx_size = |rt: &mut Runtime<Tall>| {
      let mut quit = false;
      let waker = Waker::default();
      let mut cx = Cx {
        size: rt.size,
        scale: 1.0,
        mouse: None,
        now: Duration::ZERO,
        waker: &waker,
        quit: &mut quit,
        redraw: false,
        ui: &mut rt.ui,
      };
      cx.set_window_size(300.0, 90.0);
    };
    cx_size(&mut h.rt);
    assert_eq!(h.rt.take_resize(), Some(Size::new(300.0, 90.0)));
  }

  /// A window as high as its content, a scroll area's whole, between the least and the most.
  #[test]
  fn the_window_fits_its_content() {
    struct Page {
      rows: usize,
    }
    impl App for Page {
      fn view(&mut self, ui: &mut Ui) {
        ui.fit_window_height(200.0, 50.0, 500.0);
        ui.col(Style::new().w(grow()).h(grow()), |ui| {
          ui.el(Style::new().w(grow()).h(px(40.0)));
          ui.id("list").scroll_area(Style::new().w(grow()).h(grow()), |ui| {
            for _ in 0..self.rows {
              ui.el(Style::new().w(grow()).h(px(30.0)));
            }
          });
        });
      }
    }
    let mut h = crate::Harness::new(Page { rows: 3 }, Size::new(100.0, 100.0), 1.0);
    h.frame();
    assert_eq!(h.rt.size, Size::new(200.0, 130.0));

    // More than the most: the rest scrolls.
    h.app_mut().rows = 30;
    h.redraw();
    h.frame();
    let list = h.rt.ui.last.get(crate::Id::of("list")).unwrap();
    assert_eq!((h.rt.size, list.rect.h, list.content[1]), (Size::new(200.0, 500.0), 460.0, 900.0));

    // Nothing in it: the least.
    h.app_mut().rows = 0;
    h.redraw();
    h.frame();
    assert_eq!(h.rt.size, Size::new(200.0, 50.0));
  }

  /// An image from pixels shows; one image for the same pixels, kept while built, then dropped.
  #[test]
  fn images_from_pixels_live_while_built() {
    const RED: [u8; 16] = [255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255];
    struct Logo(usize);
    impl App for Logo {
      fn view(&mut self, ui: &mut Ui) {
        for _ in 0..self.0 {
          ui.rgba_image(2, 2, &RED, Style::new().w(px(20.0)).h(px(20.0)));
        }
      }
    }
    let mut h = crate::Harness::new(Logo(2), Size::new(40.0, 40.0), 1.0);
    h.frame();
    let images: Vec<_> = h.rt.ui.pictures.iter().map(|p| p.1).collect();
    assert_eq!(images.len(), 1, "the same pixels, one image");
    assert_eq!(h.rt.images.size(images[0]), Some((2, 2)));
    assert_eq!(
      (h.render().pixel(10.0, 30.0), h.render().pixel(30.0, 30.0)),
      ([255, 0, 0, 255], [0, 0, 0, 255])
    );

    // Built again: kept; not built: dropped.
    h.redraw();
    h.frame();
    assert_eq!(h.rt.images.size(images[0]), Some((2, 2)));
    h.app_mut().0 = 0;
    h.redraw();
    h.frame();
    assert_eq!((h.rt.images.size(images[0]), h.rt.ui.pictures.len()), (None, 0));
  }

  /// A decoded picture shows as one image for it and its clones, kept while built, then dropped;
  /// another decode of the same file is another image.
  #[test]
  fn bitmaps_live_while_built() {
    struct Photos(Vec<crate::Bitmap>);
    impl App for Photos {
      fn view(&mut self, ui: &mut Ui) {
        for b in &self.0 {
          ui.image(b, Style::new().w(px(32.0)).h(px(24.0)));
        }
      }
    }

    let file = include_bytes!("../tests/images/quadrants.jpg");
    let one = crate::Bitmap::decode(file, 32).unwrap();
    let photos = vec![one.clone(), one, crate::Bitmap::decode(file, 32).unwrap()];
    let mut h = crate::Harness::new(Photos(photos), Size::new(96.0, 24.0), 1.0);
    h.frame();
    let images: Vec<_> = h.rt.ui.pictures.iter().map(|p| p.1).collect();
    assert_eq!(images.len(), 2, "a clone is the same picture");
    assert_eq!(h.rt.images.size(images[0]), Some((32, 24)));
    let red = h.render().pixel(4.0, 4.0);
    assert!(red[0] > 200 && red[1] < 60 && red[2] < 60, "{red:?}");

    // Shown, the pixels are the bitmap's own allocation, not a copy.
    let kept = h.cpu.image_pixels(images[0]).unwrap();
    assert!(std::sync::Arc::ptr_eq(kept, &h.app().0[0].px));

    h.redraw();
    h.frame();
    assert_eq!(h.rt.ui.pictures.len(), 2);
    h.app_mut().0.clear();
    h.redraw();
    h.frame();
    assert_eq!((h.rt.images.size(images[0]), h.rt.ui.pictures.len()), (None, 0));
  }

  #[test]
  fn virtual_clock() {
    let mut rt = runtime();
    rt.advance(Duration::from_millis(16));
    assert_eq!(rt.now(), Duration::from_millis(16));
  }

  /// A count with a label built before its button, a box that a toggle moves down, a fade on
  /// the box's hover, a timer, and a line from a background thread.
  #[derive(Default)]
  struct Ui1 {
    count: i32,
    shift: bool,
    /// What the last view saw.
    saw_hover: bool,
    fade: f32,
    timer: bool,
    views: usize,
    rx: Option<mpsc::Receiver<String>>,
    line: String,
  }

  impl App for Ui1 {
    fn view(&mut self, ui: &mut Ui) {
      self.views += 1;
      if let Some(line) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
        self.line = line;
      }

      let sq = Style::new().w(px(40.0)).h(px(40.0));
      ui.id("count").text(self.count, TextStyle::new(crate::Font::ui(13.0), [1.0; 4]));
      if ui.id("plus").el(sq).clicked {
        self.count += 1;
      }

      if self.shift {
        ui.el(sq);
      }

      let b = Id::of("box");
      self.saw_hover = ui.hovered(b);
      self.fade = ui.animate(b, if self.saw_hover { 1.0 } else { 0.0 }, Transition::linear(4.0));
      ui.with_id(b).el(sq);
      if self.timer {
        ui.request_frame_in(Duration::from_millis(100));
        self.timer = false;
      }

      ui.id("line").text(&self.line, TextStyle::new(crate::Font::ui(13.0), [1.0; 4]));
    }
  }

  fn ui_runtime() -> Runtime<Ui1> {
    let clock = Clock::Virtual(Duration::ZERO);
    let clipboard = Box::new(MemClipboard::default());
    Runtime::new(Ui1::default(), Size::new(200.0, 200.0), 1.0, clock, clipboard)
  }

  fn text(rt: &Runtime<Ui1>, name: &str) -> String {
    let t = &rt.ui.last;
    let Kind::Text { range, .. } = t.get(Id::of(name)).unwrap().kind else { panic!() };
    t.str(range.0, range.1).to_owned()
  }

  fn click(rt: &mut Runtime<Ui1>, x: f32, y: f32) {
    let (pos, button, mods) = (Point::new(x, y), MouseButton::Left, Modifiers::empty());
    rt.event(Event::MouseDown { pos, button, clicks: 1, mods });
    rt.event(Event::MouseUp { pos, button, mods });
  }

  #[test]
  fn clicks_reach_the_view_before_the_next_frame() {
    let mut rt = ui_runtime();
    rt.frame();
    let r = rt.ui.last.rect(Id::of("plus")).unwrap();
    // Three clicks between frames: each is seen once, by a view run right away.
    for _ in 0..3 {
      click(&mut rt, r.x + 5.0, r.y + 5.0);
    }

    assert_eq!((rt.app.count, rt.app.views), (3, 4));
    assert!(rt.needs_frame());
    rt.frame();
    // The label built before the button shows the new count in the very next frame.
    assert_eq!((text(&rt, "count"), rt.app.count), ("3".into(), 3));
  }

  #[test]
  fn a_cancelled_press_does_not_click() {
    let mut rt = ui_runtime();
    rt.frame();
    let r = rt.ui.last.rect(Id::of("plus")).unwrap();
    let (pos, button, mods) =
      (Point::new(r.x + 5.0, r.y + 5.0), MouseButton::Left, Modifiers::empty());
    rt.event(Event::MouseDown { pos, button, clicks: 1, mods });
    // Another window took the capture: the release that follows, still over it, is not a click.
    rt.cancel_press();
    rt.event(Event::MouseUp { pos, button, mods });
    assert_eq!(rt.app.count, 0);
    click(&mut rt, pos.x, pos.y);
    assert_eq!(rt.app.count, 1);
  }

  #[test]
  fn hover_follows_the_new_layout_in_the_same_frame() {
    let mut rt = ui_runtime();
    rt.frame();
    let b = rt.ui.last.rect(Id::of("box")).unwrap();

    // Just under the box: nothing hovered.
    rt.event(Event::MouseMove {
      pos: Point::new(b.x + 5.0, b.y + b.h + 5.0),
      mods: Modifiers::empty(),
    });
    assert!(!rt.needs_frame());

    // The box moves under the pointer: the view runs again and sees the hover.
    rt.app.shift = true;
    rt.redraw();
    rt.frame();
    assert_eq!((rt.app.saw_hover, rt.ui_passes), (true, 2));

    // The fade starts at 0 and runs frames until it gets to 1 in 250 ms.
    assert_eq!(rt.app.fade, 0.0);
    assert!(rt.needs_frame());
    rt.advance(Duration::from_millis(125));
    rt.frame();
    assert_eq!((rt.app.fade, rt.ui_passes), (0.5, 1));
    rt.advance(Duration::from_millis(125));
    rt.frame();
    assert_eq!(rt.app.fade, 1.0);
    assert!(!rt.needs_frame());
  }

  #[test]
  fn hover_that_moves_its_element_away_settles() {
    /// A box that jumps down while hovered, out from under the pointer.
    struct Dodge;
    impl App for Dodge {
      fn view(&mut self, ui: &mut Ui) {
        let b = Id::of("dodge");
        let top = if ui.hovered(b) { 100.0 } else { 0.0 };
        ui.el(Style::new().h(px(top)));
        ui.with_id(b).el(Style::new().w(px(40.0)).h(px(40.0)));
      }
    }

    let clock = Clock::Virtual(Duration::ZERO);
    let mut rt =
      Runtime::new(Dodge, Size::new(200.0, 200.0), 1.0, clock, Box::new(MemClipboard::default()));
    rt.event(Event::MouseMove { pos: Point::new(5.0, 5.0), mods: Modifiers::empty() });
    let mut frames = 0;
    while rt.needs_frame() && frames < 10 {
      rt.frame();
      frames += 1;
    }

    assert!(frames <= 3 && !rt.needs_frame(), "{frames}");
  }

  #[test]
  fn timers_wake_when_due() {
    let mut rt = ui_runtime();
    rt.app.timer = true;
    rt.frame();
    assert_eq!(rt.due_in(), Some(Duration::from_millis(100)));
    rt.advance(Duration::from_millis(60));
    assert!(!rt.needs_frame());
    rt.advance(Duration::from_millis(40));
    assert!(rt.needs_frame());
    rt.frame();
    assert!(!rt.needs_frame() && rt.due_in().is_none());
  }

  /// A panel with bindings around a focusable item with its own; the app binds too.
  #[derive(Default)]
  struct Keyed {
    log: Vec<String>,
    item_takes: bool,
  }

  const ITEM_KEYS: &[Binding] = &[Binding::new(Shortcut::char('z').cmd(), Command::Undo)];
  const PANEL_KEYS: &[Binding] = &[
    Binding::new(Shortcut::char('z').cmd(), Command::Action("panel undo")),
    Binding::new(Shortcut::char('p').cmd(), Command::Action("panel")),
  ];
  const APP_KEYS: &[Binding] = &[
    Binding::new(Shortcut::char('p').cmd(), Command::Action("app")),
    Binding::new(Shortcut::char('n').cmd(), Command::Action("new")),
  ];

  impl App for Keyed {
    fn keymap(&self) -> &[Binding] {
      APP_KEYS
    }

    fn event(&mut self, _cx: &mut Cx, ev: &Event) -> bool {
      match ev {
        Event::Command(c @ Command::Action(_)) => self.log.push(format!("app {c:?}")),
        Event::Text(s) => self.log.push(format!("app {s}")),
        _ => return false,
      }

      true
    }

    fn view(&mut self, ui: &mut Ui) {
      let (panel, item) = (Id::of("panel"), Id::of("item"));
      ui.keymap(PANEL_KEYS).with_id(panel).col(Style::new(), |ui| {
        if let Some(c) = ui.command(item) {
          match self.item_takes {
            true => self.log.push(format!("item {c:?}")),
            false => ui.pass(item),
          }
        }

        let sq = Style::new().w(px(20.0)).h(px(20.0)).focusable();
        ui.keymap(ITEM_KEYS).with_id(item).el(sq);
      });
      if let Some(c) = ui.command(panel) {
        self.log.push(format!("panel {c:?}"));
      }
    }
  }

  #[test]
  fn bindings_go_from_the_focused_element_up_to_the_app() {
    let clock = Clock::Virtual(Duration::ZERO);
    let size = Size::new(100.0, 100.0);
    let mut rt =
      Runtime::new(Keyed::default(), size, 1.0, clock, Box::new(MemClipboard::default()));
    rt.frame();
    let key = |rt: &mut Runtime<Keyed>, c: char| {
      let k =
        KeyEvent { key: Key::Char(c), text: None, code: Code::KeyA, mods: CMD, repeat: false };
      rt.event(Event::KeyDown(k))
    };

    // No focus: only the app's bindings; a key nobody binds is unused.
    assert!(!key(&mut rt, 'z'));
    assert!(key(&mut rt, 'n'));
    assert!(rt.event(Event::Text("a".into())));

    // Focused: the item's binding, else (passed) the panel's, which also beats the app's.
    rt.ui.set_focus(Some(Id::of("item")));
    rt.app.item_takes = true;
    assert!(key(&mut rt, 'z'));
    rt.app.item_takes = false;
    assert!(key(&mut rt, 'z'));
    assert!(key(&mut rt, 'p'));
    assert!(key(&mut rt, 'n'));
    let log = [
      "app Action(\"new\")",
      "app a",
      "item Undo",
      "panel Action(\"panel undo\")",
      "panel Action(\"panel\")",
      "app Action(\"new\")",
    ];
    assert_eq!(rt.app.log, log);

    // Tab with nothing taking it moves focus; with one element it stays there.
    rt.ui.set_focus(None);
    assert!(rt.event(Event::Command(Command::InsertTab)));
    assert_eq!(rt.ui.focus(), Some(Id::of("item")));
    assert!(rt.event(Event::Command(Command::InsertBacktab)));
    assert_eq!(rt.ui.focus(), Some(Id::of("item")));
  }

  /// A command chosen in the menu bar goes from the focused element up to those that bind it,
  /// then the app; it can run while one of them binds it.
  #[test]
  fn menu_commands_reach_who_binds_them() {
    let clock = Clock::Virtual(Duration::ZERO);
    let size = Size::new(100.0, 100.0);
    let mut rt =
      Runtime::new(Keyed::default(), size, 1.0, clock, Box::new(MemClipboard::default()));
    rt.frame();
    assert!(!rt.can(Command::Undo) && rt.can(Command::Action("new")));

    rt.ui.set_focus(Some(Id::of("item")));
    assert!(rt.can(Command::Undo) && rt.can(Command::Action("panel")));
    assert!(!rt.can(Command::Copy));
    // The item passes it on: the panel above, which binds it, takes it.
    assert!(rt.event(Event::Command(Command::Action("panel"))));
    rt.app.item_takes = true;
    assert!(rt.event(Event::Command(Command::Undo)));
    assert!(rt.event(Event::Command(Command::Action("new"))));
    let log = ["panel Action(\"panel\")", "item Undo", "item Action(\"new\")"];
    assert_eq!(rt.app.log, log);
  }

  /// Counts its views, and the views run when each key came.
  #[derive(Default)]
  struct Views {
    views: usize,
    at_key: Vec<usize>,
  }

  impl App for Views {
    fn view(&mut self, _: &mut Ui) {
      self.views += 1;
    }

    fn event(&mut self, _: &mut Cx, ev: &Event) -> bool {
      if let Event::KeyDown(_) = ev {
        self.at_key.push(self.views);
      }

      false
    }
  }

  /// A wake lays the view out again before the next key, whether the platform asked for a
  /// frame since or not: the key meets what the view shows after the work it woke for.
  #[test]
  fn a_wake_refreshes_the_view_before_a_key() {
    let clock = Clock::Virtual(Duration::ZERO);
    let size = Size::new(100.0, 100.0);
    let mut rt =
      Runtime::new(Views::default(), size, 1.0, clock, Box::new(MemClipboard::default()));
    rt.frame();
    let k = KeyEvent {
      key: Key::Char('a'),
      text: None,
      code: Code::KeyA,
      mods: Modifiers::empty(),
      repeat: false,
    };
    rt.event(Event::KeyDown(k));
    assert_eq!(rt.app.at_key, [rt.app.views], "no wake: the last frame's view");

    rt.waker().wake();
    assert!(rt.needs_frame());
    let views = rt.app.views;
    rt.event(Event::KeyDown(k));
    assert!(rt.app.at_key[1] > views, "a wake the platform saw: laid out again");

    rt.frame();
    rt.waker().wake();
    let views = rt.app.views;
    rt.event(Event::KeyDown(k));
    assert!(rt.app.at_key[2] > views, "a wake it didn't see yet: laid out again");
    assert!(rt.needs_frame(), "the wake still draws");
  }

  /// An app that focuses its field on a letter and leaves the key unused.
  #[derive(Default)]
  struct Search;

  impl App for Search {
    fn view(&mut self, ui: &mut Ui) {
      ui.id("field").el(Style::new().w(px(20.0)).h(px(20.0)).focusable());
    }

    fn event(&mut self, cx: &mut Cx, ev: &Event) -> bool {
      if let Event::KeyDown(k) = ev
        && k.is(Shortcut::char('a'))
      {
        cx.focus(Some(Id::of("field")));
      }

      false
    }
  }

  /// A key that only moved the focus is unused, so the platform's text input still types it;
  /// the new focus draws.
  #[test]
  fn a_key_that_only_moves_focus_is_unused() {
    let clock = Clock::Virtual(Duration::ZERO);
    let size = Size::new(100.0, 100.0);
    let mut rt = Runtime::new(Search, size, 1.0, clock, Box::new(MemClipboard::default()));
    rt.frame();
    let k = KeyEvent {
      key: Key::Char('a'),
      text: None,
      code: Code::KeyA,
      mods: Modifiers::empty(),
      repeat: false,
    };
    assert!(!rt.event(Event::KeyDown(k)));
    assert_eq!(rt.ui.focus(), Some(Id::of("field")));
    assert!(rt.needs_frame());
  }

  /// A focusable item in a panel that binds keys only when the window is wide.
  #[derive(Default)]
  struct Wide(Vec<String>);

  impl App for Wide {
    fn view(&mut self, ui: &mut Ui) {
      let panel = Id::of("panel");
      if ui.size().w > 150.0 {
        ui.keymap(PANEL_KEYS);
      }

      ui.with_id(panel).col(Style::new(), |ui| {
        ui.id("item").el(Style::new().w(px(20.0)).h(px(20.0)).focusable());
      });
      if let Some(c) = ui.command(panel) {
        self.0.push(format!("{c:?}"));
      }
    }
  }

  #[test]
  fn a_key_after_a_resize_sees_its_layout() {
    let clock = Clock::Virtual(Duration::ZERO);
    let (size, clip) = (Size::new(100.0, 100.0), Box::new(MemClipboard::default()));
    let mut rt = Runtime::new(Wide::default(), size, 1.0, clock, clip);
    rt.frame();
    rt.ui.set_focus(Some(Id::of("item")));
    // Laid out wide, with the panel's bindings, before the key goes to it.
    rt.resize(Size::new(200.0, 100.0), 1.0);
    let k =
      KeyEvent { key: Key::Char('p'), text: None, code: Code::KeyA, mods: CMD, repeat: false };
    assert!(rt.event(Event::KeyDown(k)));
    assert_eq!(rt.app.0, ["Action(\"panel\")"]);
  }

  #[test]
  fn the_view_measures_text_as_the_layout_does() {
    #[derive(Default)]
    struct Measured(f32);
    impl App for Measured {
      fn view(&mut self, ui: &mut Ui) {
        let style = TextStyle::new(crate::Font::ui(20.0), [1.0; 4]);
        self.0 = ui.measure("1,234.5", style);
        ui.id("t").text("1,234.5", style.nowrap());
      }
    }

    let clock = Clock::Virtual(Duration::ZERO);
    let size = Size::new(200.0, 100.0);
    let mut rt =
      Runtime::new(Measured::default(), size, 2.0, clock, Box::new(MemClipboard::default()));
    rt.frame();
    assert!(rt.app.0 > 40.0, "{}", rt.app.0);
    // The layout's width, snapped to pixels.
    assert!((rt.ui.last.rect(Id::of("t")).unwrap().w - rt.app.0).abs() <= 0.5);

    // Outside a runtime there is nothing to measure with.
    let mut ui = Ui::new(UiState::default(), size, None, Duration::ZERO);
    assert_eq!(ui.measure("1", TextStyle::new(crate::Font::ui(20.0), [1.0; 4])), 0.0);
  }

  #[test]
  fn background_work_shows_after_a_wake() {
    let mut rt = ui_runtime();
    let (tx, rx) = mpsc::channel();
    rt.app.rx = Some(rx);
    rt.frame();
    assert!(!rt.needs_frame());

    let waker = rt.waker().clone();
    std::thread::spawn(move || {
      tx.send("loaded 42 rows".to_owned()).unwrap();
      waker.wake();
    })
    .join()
    .unwrap();
    assert!(rt.needs_frame());
    rt.frame();
    assert_eq!(text(&rt, "line"), "loaded 42 rows");
  }

  /// The quit hint shows in the middle of the window over the view, fades in and out, and is gone
  /// after its time, asking for no more frames.
  #[test]
  fn the_quit_hint_shows_for_its_time() {
    let mut h = crate::Harness::new(Probe::default(), Size::new(400.0, 300.0), 1.0);
    let ground = h.render().pixel(200.0, 150.0);
    h.rt.control(Control::Hint("Press ⌘Q again to quit".into(), Duration::from_millis(1500)));
    h.wait(Duration::from_millis(400));
    let r = h.rect(Id::of("nimbo.quit-hint")).expect("the hint shows");
    // On the pixel grid: an odd width centres half a pixel off.
    assert!((r.x + r.w / 2.0 - 200.0).abs() <= 0.5 && (r.y + r.h / 2.0 - 150.0).abs() <= 0.5);
    let shown = h.render().pixel(200.0, 150.0);
    assert_ne!(shown, ground);
    assert!(h.find(Role::StaticText, "Press ⌘Q again to quit").is_some());

    h.wait(Duration::from_millis(1200));
    assert!(h.rect(Id::of("nimbo.quit-hint")).is_none());
    assert_eq!(h.render().pixel(200.0, 150.0), ground);
    assert!(!h.needs_frame());
  }
}
