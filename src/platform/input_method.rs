// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! No input method of the app's where it isn't macOS (Windows, Linux): none is bundled, none
//! installs, and the requests find none running ([crate::input_method]).

use std::path::{Path, PathBuf};

use crate::Error;
use crate::input_method::bundle::Plist;
use crate::input_method::{Client, Inserted, NotInserted, Status};

const WHY: &str = "an input method of the app's is macOS's";

pub fn bundle_path() -> Option<PathBuf> {
  None
}

pub fn input_methods() -> PathBuf {
  PathBuf::new()
}

pub fn info(_path: &Path) -> Result<Plist, Error> {
  Err(Error::Unsupported(WHY.into()))
}

pub fn status(_id: &str) -> Status {
  Status::NotInstalled
}

pub fn register(_path: &Path) -> Result<(), Error> {
  Err(Error::Unsupported(WHY.into()))
}

pub fn drop_stale_caches(_id: &str) {}

pub fn enable(_id: &str) -> Result<(), Error> {
  Err(Error::Unsupported(WHY.into()))
}

pub fn select(_id: &str) -> Result<(), Error> {
  Err(Error::Unsupported(WHY.into()))
}

pub fn disable(_id: &str) {}

pub fn ended(_id: &str) {}

pub fn restart(_path: &Path, _id: &str) {}

pub fn unquarantine(_path: &Path) {}

pub fn symlink(_target: &Path, _at: &Path) -> std::io::Result<()> {
  Err(std::io::Error::other(WHY))
}

pub fn insert(_id: &str, _text: &str) -> Result<Inserted, NotInserted> {
  Err(NotInserted::NotRunning)
}

pub fn client(_id: &str) -> Result<Client, NotInserted> {
  Err(NotInserted::NotRunning)
}

pub fn serve() -> Error {
  Error::Unsupported(WHY.into())
}
