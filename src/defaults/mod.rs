// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app's settings, kept on disk between launches, as SwiftUI's `UserDefaults` and
//! `@AppStorage`: typed keys with their defaults ([AppStorage]), read and written through a store
//! ([UserDefaults]), and a view's control bound to one ([crate::Ui::app_storage]).
//!
//! The app's own store ([UserDefaults::standard]) is `defaults.json` in its settings folder
//! ([crate::paths::config_dir]), read when it is first used and written after each change. A
//! write goes to a file of its own, then takes the old one's place, so the file is the old one or
//! the new one whole, never half written; a file there that isn't the store's (the app's own
//! settings by that name, a hand edit gone wrong) is moved aside to `defaults.json.unreadable`,
//! never lost. Every window, and every thread, of the app shares one
//! store: a value set in one is read in all at once, and the windows that read it redraw.
//!
//! ```no_run
//! use nimbo::defaults::{AppStorage, UserDefaults};
//!
//! const WRAP: AppStorage<bool> = AppStorage::new("wrap", true);
//! const NAME: AppStorage<String> = AppStorage::new("name", "Anonymous");
//! const ZOOM: AppStorage<f64> = AppStorage::new("zoom", 1.0);
//!
//! let defaults = UserDefaults::standard();
//! if defaults.get(&NAME) == "Anonymous" {
//!   defaults.set(&NAME, "Ann".into());
//! }
//!
//! defaults.set(&ZOOM, defaults.get(&ZOOM) * 1.25);
//! defaults.remove(&WRAP);
//! ```
//!
//! Writes happen on a thread of their own, several changes in a row (a slider dragged) as one;
//! the app's end waits for the last ([crate::Main::on_quit] runs before). Another process that
//! writes the same file (a second instance, a helper) loses nothing: a write puts the keys
//! changed here over the file as it is on disk.

mod json;

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::time::Duration;

use crate::diag::say;

/// A setting's key and its value until one is set, as SwiftUI's `@AppStorage("wrap") var wrap =
/// true`: `const WRAP: AppStorage<bool> = AppStorage::new("wrap", true)`. A `String` key's
/// default is a `&'static str`, a list's a slice of them, its type named for the array to coerce:
/// `AppStorage::<Vec<String>>::new("recent", &[])` ([Stored::Const]).
pub struct AppStorage<T: Stored> {
  key: &'static str,
  default: T::Const,
}

impl<T: Stored> AppStorage<T> {
  pub const fn new(key: &'static str, default: T::Const) -> Self {
    Self { key, default }
  }

  /// What it reads as while the store has no value of its type for it.
  pub fn default_value(&self) -> T {
    T::from_const(self.default)
  }
}

impl<T: Stored> Clone for AppStorage<T> {
  fn clone(&self) -> Self {
    *self
  }
}

impl<T: Stored> Copy for AppStorage<T> {}

impl<T: Stored> fmt::Debug for AppStorage<T> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_tuple("AppStorage").field(&self.key).finish()
  }
}

/// A value as the file holds it.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Value {
  Bool(bool),
  Int(i64),
  Float(f64),
  String(String),
  List(Vec<Value>),
}

/// A type a setting can be: `bool`, the numbers, `String`, `Vec<String>`, or an app's own (an
/// enum kept by name, as SwiftUI keeps a `RawRepresentable` one).
///
/// ```
/// use nimbo::defaults::{AppStorage, Stored, Value};
///
/// #[derive(Clone, Copy, PartialEq)]
/// enum Look {
///   System,
///   Light,
///   Dark,
/// }
///
/// impl Stored for Look {
///   type Const = Self;
///
///   fn from_const(c: Self) -> Self {
///     c
///   }
///
///   fn to_value(&self) -> Value {
///     let name = match self {
///       Look::System => "system",
///       Look::Light => "light",
///       Look::Dark => "dark",
///     };
///     Value::String(name.into())
///   }
///
///   fn from_value(v: &Value) -> Option<Self> {
///     match v {
///       Value::String(s) if s == "light" => Some(Look::Light),
///       Value::String(s) if s == "dark" => Some(Look::Dark),
///       Value::String(s) if s == "system" => Some(Look::System),
///       _ => None,
///     }
///   }
/// }
///
/// const LOOK: AppStorage<Look> = AppStorage::new("look", Look::System);
/// ```
pub trait Stored: Clone + PartialEq + 'static {
  /// What a key's default is written as in a `const`: the type itself, `&'static str` for a
  /// `String`, `&'static [&'static str]` for a `Vec<String>`.
  type Const: Copy + 'static;

  fn from_const(c: Self::Const) -> Self;

  fn to_value(&self) -> Value;

  /// `None` for a value of another type (the file edited, the key's type changed): the key reads
  /// as its default.
  fn from_value(v: &Value) -> Option<Self>;
}

impl Stored for bool {
  type Const = Self;

  fn from_const(c: Self) -> Self {
    c
  }

  fn to_value(&self) -> Value {
    Value::Bool(*self)
  }

  fn from_value(v: &Value) -> Option<Self> {
    if let Value::Bool(b) = v { Some(*b) } else { None }
  }
}

/// Whole numbers, as [Value::Int]: one out of the type's range reads as the default.
macro_rules! int {
  ($($t:ty),*) => {$(
    impl Stored for $t {
      type Const = Self;

      fn from_const(c: Self) -> Self {
        c
      }

      fn to_value(&self) -> Value {
        Value::Int(i64::from(*self))
      }

      fn from_value(v: &Value) -> Option<Self> {
        if let Value::Int(n) = v { (*n).try_into().ok() } else { None }
      }
    }
  )*};
}

int!(i32, i64, u32);

/// Floats, as [Value::Float]; a whole number written by hand (`2`) reads as one too.
macro_rules! float {
  ($($t:ty),*) => {$(
    impl Stored for $t {
      type Const = Self;

      fn from_const(c: Self) -> Self {
        c
      }

      fn to_value(&self) -> Value {
        Value::Float(f64::from(*self))
      }

      fn from_value(v: &Value) -> Option<Self> {
        match *v {
          Value::Float(f) => Some(f as $t),
          Value::Int(n) => Some(n as $t),
          _ => None,
        }
      }
    }
  )*};
}

float!(f32, f64);

impl Stored for String {
  type Const = &'static str;

  fn from_const(c: &'static str) -> Self {
    c.into()
  }

  fn to_value(&self) -> Value {
    Value::String(self.clone())
  }

  fn from_value(v: &Value) -> Option<Self> {
    if let Value::String(s) = v { Some(s.clone()) } else { None }
  }
}

/// A list of strings (the recent files), read whole or not at all.
impl Stored for Vec<String> {
  type Const = &'static [&'static str];

  fn from_const(c: &'static [&'static str]) -> Self {
    c.iter().map(|s| s.to_string()).collect()
  }

  fn to_value(&self) -> Value {
    Value::List(self.iter().map(|s| Value::String(s.clone())).collect())
  }

  fn from_value(v: &Value) -> Option<Self> {
    let Value::List(items) = v else { return None };
    items.iter().map(String::from_value).collect()
  }
}

// MARK: Store

/// A store of settings, as SwiftUI's `UserDefaults`: the app's own ([UserDefaults::standard]) or
/// a file of the app's choice ([UserDefaults::open]). Cheap to clone, each clone the same store,
/// usable from any thread.
#[derive(Clone)]
pub struct UserDefaults(Arc<Handle>);

/// What the app's handles on a store share; its writer holds the store alone, so a path opened
/// again once every handle went is read again.
struct Handle {
  store: Arc<Shared>,
}

/// Woken when a value changes: a window that reads the store ([crate::Ui::app_storage]), held
/// weakly, so a closed window's goes with it.
pub(crate) type Watcher = Arc<dyn Fn() + Send + Sync>;

struct Shared {
  /// `None` in memory only.
  path: Option<PathBuf>,
  state: Mutex<State>,
  /// The writer finished a write.
  wrote: Condvar,
}

#[derive(Default)]
struct State {
  values: BTreeMap<String, Value>,
  /// Set (`Some`) or removed since the writer last took them.
  dirty: BTreeMap<String, Option<Value>>,
  writing: bool,
  /// Why the last write failed, until one succeeds.
  error: Option<(io::ErrorKind, String)>,
  /// What the writer has to say, logged by whoever takes it with no lock held: the app's logger
  /// may open a store, which waits for the write.
  said: Vec<String>,
  /// Writers logging their lines now: only [finish] waits for them, since the logger may open a
  /// store.
  telling: usize,
  watchers: Vec<Weak<dyn Fn() + Send + Sync>>,
}

/// Where [UserDefaults::standard] keeps the running app's: set as [crate::app] starts.
static STANDARD: OnceLock<PathBuf> = OnceLock::new();
/// The running app's store, open from its first use to the process's end.
static APP: OnceLock<UserDefaults> = OnceLock::new();
/// The stores open in this process by path: one each, however often opened.
static OPEN: Mutex<Vec<Open>> = Mutex::new(Vec::new());

/// A store in [OPEN]: its handles, and the store itself, alive while its writer works.
struct Open {
  path: PathBuf,
  handle: Weak<Handle>,
  store: Weak<Shared>,
}

thread_local! {
  /// [UserDefaults::standard] where no app runs: tests and the harness, each test its own.
  static MEMORY: UserDefaults = UserDefaults::memory();
}

/// A write that failed is tried this many times more, this far apart: Windows refuses to replace
/// a file another program has open for a moment (an indexer, an antivirus).
const RETRIES: u32 = 3;
const RETRY: Duration = Duration::from_millis(50);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
  m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl UserDefaults {
  /// The app's own store, `defaults.json` in [crate::paths::config_dir] by its id, once
  /// [crate::app] started (in its start closure and after, from any thread). Outside an app (the
  /// harness, tests) one in memory per thread, so tests running side by side don't share values.
  pub fn standard() -> Self {
    match STANDARD.get() {
      Some(path) => {
        let mut unread = None;
        let store = APP.get_or_init(|| Self::opened(path, &mut unread)).clone();
        if let Some(why) = unread {
          say!(Warn, "settings: {why}");
        }

        store
      }
      None => MEMORY.with(Self::clone),
    }
  }

  /// The store in the file at `path`, read now (none or unreadable: empty, the reason logged),
  /// as SwiftUI's `UserDefaults(suiteName:)`. A path opened again while a handle to it lives is
  /// that same store; once none does, the file is read again, after the last write.
  pub fn open(path: impl Into<PathBuf>) -> Self {
    let mut unread = None;
    let store = Self::opened(path.into(), &mut unread);
    if let Some(why) = unread {
      say!(Warn, "settings: {why}");
    }

    store
  }

  /// [UserDefaults::open], with why its file didn't read in `unread`: logged by the caller once
  /// it holds no lock, since the app's logger may open a store.
  fn opened(path: impl Into<PathBuf>, unread: &mut Option<String>) -> Self {
    let path = path.into();
    let mut open = lock(&OPEN);
    open.retain(|o| o.store.strong_count() > 0);
    let same = open.iter().filter(|o| o.path == path);
    if let Some(h) = same.clone().find_map(|o| o.handle.upgrade()) {
      return Self(h);
    }

    // Its handles went while its writer works: read once that write is on disk. The entry stays
    // till the writer ends, so the app's end waits for its lines.
    same.filter_map(|o| o.store.upgrade()).for_each(|s| _ = s.flush());

    let values = read(&path).unwrap_or_else(|e| {
      *unread = Some(format!("{}: {e}", path.display()));
      BTreeMap::new()
    });
    let state = Mutex::new(State { values, ..State::default() });
    let store = Arc::new(Shared { path: Some(path.clone()), state, wrote: Condvar::new() });
    let handle = Arc::new(Handle { store });
    open.push(Open { path, handle: Arc::downgrade(&handle), store: Arc::downgrade(&handle.store) });
    Self(handle)
  }

  fn memory() -> Self {
    let store = Arc::new(Shared { path: None, state: Mutex::default(), wrote: Condvar::new() });
    Self(Arc::new(Handle { store }))
  }

  /// The file it keeps, `None` for one in memory.
  pub fn path(&self) -> Option<&Path> {
    self.0.store.path.as_deref()
  }

  /// The value set for `key`, else its default ([AppStorage::default_value]).
  pub fn get<T: Stored>(&self, key: &AppStorage<T>) -> T {
    let st = lock(&self.0.store.state);
    st.values.get(key.key).and_then(T::from_value).unwrap_or_else(|| key.default_value())
  }

  /// Sets `key` to `v`, written soon after; the windows that read the store redraw when it
  /// changed.
  pub fn set<T: Stored>(&self, key: &AppStorage<T>, v: T) {
    self.put(key.key, Some(v.to_value()));
  }

  /// Removes `key`'s value: it reads as its default again.
  pub fn remove<T: Stored>(&self, key: &AppStorage<T>) {
    self.put(key.key, None);
  }

  /// The value of the crate's own `key`, one made as the app runs (a window's frame:
  /// [crate::Config::frame_autosave_name]).
  pub(crate) fn value(&self, key: &str) -> Option<Value> {
    lock(&self.0.store.state).values.get(key).cloned()
  }

  /// Sets the crate's own `key` to `v`, written soon after; no view reads it, so none is told.
  pub(crate) fn keep(&self, key: &str, v: Value) {
    self.store(key, Some(v), false);
  }

  /// Sets or removes `key`'s value, the watchers told of a change.
  fn put(&self, key: &str, v: Option<Value>) {
    self.store(key, v, true);
  }

  /// [UserDefaults::put], the watchers told only when `tell`.
  fn store(&self, key: &str, v: Option<Value>, tell: bool) {
    let mut st = lock(&self.0.store.state);
    if st.values.get(key) == v.as_ref() {
      return;
    }

    match &v {
      Some(v) => st.values.insert(key.into(), v.clone()),
      None => st.values.remove(key),
    };

    st.watchers.retain(|w| w.strong_count() > 0);
    let watchers: Vec<_> = st.watchers.iter().filter_map(Weak::upgrade).collect();
    if self.0.store.path.is_some() {
      st.dirty.insert(key.into(), v);
      if !st.writing {
        st.writing = true;
        let shared = self.0.store.clone();
        std::thread::spawn(move || writer(&shared));
      }
    }

    drop(st);
    if tell {
      watchers.iter().for_each(|w| w());
    }
  }

  /// Waits until what was set is on disk; the error of the last write when it failed (tried
  /// again at the next change).
  pub fn flush(&self) -> io::Result<()> {
    self.0.store.flush()
  }

  /// Calls `w` when a value changes, while something else holds it.
  pub(crate) fn watch(&self, w: &Watcher) {
    let mut st = lock(&self.0.store.state);
    if !st.watchers.iter().any(|x| x.as_ptr().cast::<()>() == Arc::as_ptr(w).cast::<()>()) {
      st.watchers.push(Arc::downgrade(w));
    }
  }
}

impl fmt::Debug for UserDefaults {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.debug_tuple("UserDefaults").field(&self.0.store.path).finish()
  }
}

/// The app starts: its store's file ([UserDefaults::standard]).
pub(crate) fn start(path: PathBuf) {
  _ = STANDARD.set(path);
}

/// The app ends: every store open waits for its last write, a failure logged.
pub(crate) fn finish() {
  let open: Vec<_> = lock(&OPEN).iter().filter_map(|o| o.store.upgrade()).collect();
  for s in open {
    let flushed = s.flush();
    let mut st = lock(&s.state);
    while st.telling > 0 {
      st = s.wrote.wait(st).unwrap_or_else(PoisonError::into_inner);
    }

    drop(st);
    if let Err(e) = flushed {
      say!(Warn, "settings: {e}");
    }
  }
}

/// A writer's lines ([State::said]) logged, then its [State::telling] lowered, also when the
/// logger panics.
fn tell(shared: &Shared, lines: Vec<String>) {
  struct Told<'a>(&'a Shared);
  impl Drop for Told<'_> {
    fn drop(&mut self) {
      lock(&self.0.state).telling -= 1;
      self.0.wrote.notify_all();
    }
  }

  let _told = Told(shared);
  lines.iter().for_each(|why| say!(Warn, "settings: {why}"));
}

impl Shared {
  /// [UserDefaults::flush].
  fn flush(&self) -> io::Result<()> {
    let mut st = lock(&self.state);
    while st.writing {
      st = self.wrote.wait(st).unwrap_or_else(PoisonError::into_inner);
    }

    match &st.error {
      Some((kind, why)) => Err(io::Error::new(*kind, why.clone())),
      None => Ok(()),
    }
  }
}

/// Writes what is dirty until nothing is, then ends, logging what it has to say.
fn writer(shared: &Shared) {
  let Some(path) = &shared.path else { return };
  loop {
    let mut said = Vec::new();
    let dirty = {
      let mut st = lock(&shared.state);
      if st.dirty.is_empty() {
        st.writing = false;
        st.telling += 1;
        let lines = std::mem::take(&mut st.said);
        shared.wrote.notify_all();
        drop(st);
        return tell(shared, lines);
      }

      std::mem::take(&mut st.dirty)
    };

    let mut done = write(path, &dirty, &mut said);
    for _ in 0..RETRIES {
      if done.is_ok() {
        break;
      }

      std::thread::sleep(RETRY);
      done = write(path, &dirty, &mut said);
    }

    let failed = done.err().map(|e| (e.kind(), format!("{}: {e}", path.display())));
    said.extend(failed.as_ref().map(|(_, why)| why.clone()));
    let mut st = lock(&shared.state);
    st.said.append(&mut said);
    st.error = failed;
    drop(st);
    shared.wrote.notify_all();
  }
}

/// The values in the file at `path`: none when there is no file.
fn read(path: &Path) -> io::Result<BTreeMap<String, Value>> {
  match std::fs::read_to_string(path) {
    Ok(text) => json::read(&text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
    Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
    Err(e) => Err(e),
  }
}

/// `dirty` put over the file as it is now (another process's keys kept; a file that can't be
/// read as settings moved aside to `<name>.unreadable`, not lost), written to a file of its own
/// beside it, flushed to the disk, then renamed over it; a file moved aside is told in `said`.
fn write(
  path: &Path,
  dirty: &BTreeMap<String, Option<Value>>,
  said: &mut Vec<String>,
) -> io::Result<()> {
  let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
  let mut values = match read(path) {
    Err(e) if e.kind() == io::ErrorKind::InvalidData => aside(path, &name, &e, said)?,
    read => read?,
  };

  for (k, v) in dirty {
    match v {
      Some(v) => values.insert(k.clone(), v.clone()),
      None => values.remove(k),
    };
  }

  if let Some(dir) = path.parent() {
    std::fs::create_dir_all(dir)?;
  }

  let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
  let done = synced(&tmp, &json::write(&values)).and_then(|()| std::fs::rename(&tmp, path));
  if done.is_err() {
    _ = std::fs::remove_file(&tmp);
  }

  done
}

/// The values to write over the file at `path` that read as no store (`e`): it is moved aside
/// whole to the first free `<name>.unreadable`, `.unreadable.1`, …, so one kept before stays.
/// Another writer may have moved it first: then its store goes on; a move is told in `said`.
fn aside(
  path: &Path,
  name: &str,
  e: &io::Error,
  said: &mut Vec<String>,
) -> io::Result<BTreeMap<String, Value>> {
  let to = (0..)
    .map(|n| match n {
      0 => path.with_file_name(format!("{name}.unreadable")),
      n => path.with_file_name(format!("{name}.unreadable.{n}")),
    })
    .find(|p| !p.exists())
    .unwrap_or_default();
  match std::fs::rename(path, &to) {
    Ok(()) => {}
    Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(read(path).unwrap_or_default()),
    Err(e) => return Err(e),
  }

  // Another writer's store put there meanwhile: back in its place, its values go on.
  if let Ok(values) = read(&to) {
    _ = std::fs::rename(&to, path);
    return Ok(values);
  }

  said.push(format!("{}: {e}; moved to {}", path.display(), to.display()));
  Ok(BTreeMap::new())
}

/// `text` written to a new file at `path` and flushed to the disk.
fn synced(path: &Path, text: &str) -> io::Result<()> {
  let mut f = std::fs::File::create(path)?;
  f.write_all(text.as_bytes())?;
  f.sync_all()
}

#[cfg(test)]
mod tests {
  use std::sync::atomic::{AtomicUsize, Ordering};

  use super::*;

  const ON: AppStorage<bool> = AppStorage::new("on", false);
  const COUNT: AppStorage<i32> = AppStorage::new("count", 3);
  const ZOOM: AppStorage<f32> = AppStorage::new("zoom", 1.0);
  const NAME: AppStorage<String> = AppStorage::new("name", "Anonymous");
  const RECENT: AppStorage<Vec<String>> = AppStorage::<Vec<String>>::new("recent", &["a.txt"]);

  /// A folder of the test's own under the system's temporary one, empty.
  fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nimbo-defaults-{}-{name}", std::process::id()));
    _ = std::fs::remove_dir_all(&d);
    d
  }

  /// Unset, a key reads as its default; set, as set; removed, as its default again.
  #[test]
  fn typed_keys_with_defaults() {
    let d = UserDefaults::memory();
    assert_eq!((d.get(&ON), d.get(&COUNT), d.get(&ZOOM)), (false, 3, 1.0));
    assert_eq!((d.get(&NAME), d.get(&RECENT)), ("Anonymous".to_string(), vec!["a.txt".into()]));
    d.set(&ON, true);
    d.set(&COUNT, -7);
    d.set(&ZOOM, 1.5);
    d.set(&NAME, "Ann".into());
    d.set(&RECENT, vec!["b".to_string(), "c".to_string()]);

    assert_eq!((d.get(&ON), d.get(&COUNT), d.get(&ZOOM)), (true, -7, 1.5));
    assert_eq!((d.get(&NAME), d.get(&RECENT)), ("Ann".to_string(), vec!["b".into(), "c".into()]));
    d.remove(&NAME);
    assert_eq!(d.get(&NAME), "Anonymous");
    assert_eq!(d.path(), None);
    assert!(d.flush().is_ok());
  }

  /// A value of another type, or out of the key's range, reads as the default.
  #[test]
  fn a_value_of_another_type_is_the_default() {
    let d = UserDefaults::memory();
    d.put("count", Some(Value::String("x".into())));
    d.put("on", Some(Value::Int(1)));
    d.put("recent", Some(Value::List(vec![Value::Int(1)])));
    assert_eq!((d.get(&COUNT), d.get(&ON)), (3, false));
    assert_eq!(d.get(&RECENT), vec!["a.txt".to_string()]);
    d.put("count", Some(Value::Int(i64::MAX)));
    assert_eq!(d.get(&COUNT), 3);
    d.put("zoom", Some(Value::Int(2)));
    assert_eq!(d.get(&ZOOM), 2.0, "a whole number is a float too");
  }

  /// What was set is in the file after a flush, and a store opened on it again (the next launch)
  /// reads it; the folder is made on the first write; no temporary file is left.
  #[test]
  fn survives_a_restart() {
    let dir = dir("restart");
    let path = dir.join("sub").join("defaults.json");
    {
      let d = UserDefaults::open(&path);
      assert_eq!(d.get(&COUNT), 3);
      d.set(&COUNT, 10);
      d.set(&NAME, "Zoë \"quoted\"".into());
      d.flush().unwrap();

      assert_eq!(UserDefaults::open(&path).path(), d.path(), "the same store");
      assert!(Arc::ptr_eq(&UserDefaults::open(&path).0, &d.0));
    }

    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, "{\n  \"count\": 10,\n  \"name\": \"Zoë \\\"quoted\\\"\"\n}\n");
    let files: Vec<_> = std::fs::read_dir(dir.join("sub")).unwrap().collect();
    assert_eq!(files.len(), 1, "{files:?}");

    let d = UserDefaults::open(&path);
    assert_eq!((d.get(&COUNT), d.get(&NAME)), (10, "Zoë \"quoted\"".to_string()));
    d.remove(&COUNT);
    d.flush().unwrap();
    assert_eq!(read(&path).unwrap().len(), 1);
    _ = std::fs::remove_dir_all(&dir);
  }

  /// Another process's keys, written since this store read the file, are kept by its write; a
  /// file that isn't the store's reads as empty and is moved aside whole by the next write.
  #[test]
  fn another_writer_loses_nothing() {
    let dir = dir("merge");
    let path = dir.join("defaults.json");
    let d = UserDefaults::open(&path);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&path, "{\"theirs\": true, \"count\": 1}").unwrap();
    d.set(&COUNT, 2);
    d.flush().unwrap();

    let on_disk = read(&path).unwrap();
    assert_eq!(on_disk.get("theirs"), Some(&Value::Bool(true)));
    assert_eq!(on_disk.get("count"), Some(&Value::Int(2)));
    drop(d);

    let theirs = "{\"models\": {\"ru\": \"gigaam\"}, \"model\": null}";
    std::fs::write(&path, theirs).unwrap();
    let d = UserDefaults::open(&path);
    assert_eq!(d.get(&COUNT), 3);
    d.set(&ON, true);
    d.flush().unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\n  \"on\": true\n}\n");
    let aside = dir.join("defaults.json.unreadable");
    assert_eq!(std::fs::read_to_string(aside).unwrap(), theirs);

    std::fs::write(&path, "{").unwrap();
    d.set(&ON, false);
    d.flush().unwrap();
    let again = dir.join("defaults.json.unreadable.1");
    assert_eq!(std::fs::read_to_string(again).unwrap(), "{", "the first one kept");
    _ = std::fs::remove_dir_all(&dir);
  }

  /// Many changes from several threads at once all end up on disk, the last value of each.
  #[test]
  fn writes_from_several_threads() {
    let dir = dir("threads");
    let path = dir.join("defaults.json");
    let d = UserDefaults::open(&path);
    let threads: Vec<_> = (0..4)
      .map(|t| {
        let d = d.clone();
        std::thread::spawn(move || {
          for i in 0..=50 {
            d.put(&format!("t{t}"), Some(Value::Int(i)));
          }
        })
      })
      .collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    d.flush().unwrap();

    let on_disk = read(&path).unwrap();
    assert_eq!(on_disk.len(), 4);
    assert!(on_disk.values().all(|v| *v == Value::Int(50)), "{on_disk:?}");
    _ = std::fs::remove_dir_all(&dir);
  }

  /// A write that can't happen (the folder is a file) is the flush's error, until one succeeds.
  #[test]
  fn a_failed_write_is_the_flushs_error() {
    let dir = dir("fail");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("file"), "").unwrap();
    let d = UserDefaults::open(dir.join("file").join("defaults.json"));
    d.set(&ON, true);
    assert!(d.flush().is_err());
    assert!(d.get(&ON), "kept in memory all the same");
    _ = std::fs::remove_dir_all(&dir);
  }

  /// A watcher hears a change, not a set of the same value; one no longer held is let go.
  #[test]
  fn watchers_hear_changes() {
    let d = UserDefaults::memory();
    let heard = Arc::new(AtomicUsize::new(0));
    let h = heard.clone();
    let w: Watcher = Arc::new(move || _ = h.fetch_add(1, Ordering::Relaxed));
    d.watch(&w);
    d.watch(&w);

    d.set(&ON, true);
    d.set(&ON, true);
    assert_eq!(heard.load(Ordering::Relaxed), 1);
    drop(w);
    d.set(&ON, false);
    assert_eq!(heard.load(Ordering::Relaxed), 1);
    assert!(lock(&d.0.store.state).watchers.is_empty());
  }

  /// A path opened again once its every handle went reads the file again, though the writer that
  /// wrote it may not have ended yet.
  #[test]
  fn reopened_reads_the_file_again() {
    let dir = dir("reopen");
    let path = dir.join("defaults.json");
    for n in 0..100 {
      let d = UserDefaults::open(&path);
      d.set(&COUNT, n);
      d.flush().unwrap();
      drop(d);

      std::fs::write(&path, format!("{{\"count\": {}}}", n + 1000)).unwrap();
      assert_eq!(UserDefaults::open(&path).get(&COUNT), n + 1000);
      UserDefaults::open(&path).set(&ON, n % 2 == 0);
      assert_eq!(UserDefaults::open(&path).get(&ON), n % 2 == 0, "read after its write");
    }

    _ = std::fs::remove_dir_all(&dir);
  }

  /// Outside an app, the standard store is in memory, one per thread.
  #[test]
  fn standard_outside_an_app_is_per_thread() {
    UserDefaults::standard().set(&COUNT, 99);
    assert_eq!(UserDefaults::standard().get(&COUNT), 99);
    assert_eq!(UserDefaults::standard().path(), None);
    let other = std::thread::spawn(|| UserDefaults::standard().get(&COUNT)).join().unwrap();
    assert_eq!(other, 3);
  }
}
