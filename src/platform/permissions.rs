// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Permissions where nothing asks (Windows, Linux): every one granted at once, and Secure Input
//! never on; Windows' switches in Settings › Privacy aren't read yet.

use crate::permissions::Access;

pub fn accessibility(_prompt: bool) -> bool {
  true
}

pub fn accessibility_prompts() -> bool {
  true
}

pub fn secure_input() -> bool {
  false
}

pub fn microphone() -> Access {
  Access::Granted
}

pub fn request_microphone(done: Box<dyn FnOnce(bool) + Send>) {
  done(true);
}

pub fn system_audio() -> Access {
  Access::Granted
}

pub fn request_system_audio(done: Box<dyn FnOnce(bool) + Send>) {
  done(true);
}
