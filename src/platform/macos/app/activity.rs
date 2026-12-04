// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Activities on macOS ([crate::activity]): `NSProcessInfo`'s, with its options.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_foundation::{NSActivityOptions, NSObjectProtocol, NSProcessInfo, NSString};

use crate::activity::ActivityOptions;

/// An activity's token.
pub struct Token(Retained<ProtocolObject<dyn NSObjectProtocol>>);

// SAFETY: `NSProcessInfo` begins and ends activities from any thread; the token is only handed
// back to it.
unsafe impl Send for Token {}

pub fn begin(options: ActivityOptions, reason: &str) -> Token {
  let mut opts = NSActivityOptions::empty();
  if options.contains(ActivityOptions::USER_INITIATED) {
    opts |= NSActivityOptions::UserInitiated;
  }

  // A `PreventUserIdleDisplaySleep` power assertion, named by the reason.
  if options.contains(ActivityOptions::IDLE_DISPLAY_SLEEP_DISABLED) {
    opts |= NSActivityOptions::IdleDisplaySleepDisabled;
  }

  let (info, why) = (NSProcessInfo::processInfo(), NSString::from_str(reason));
  Token(info.beginActivityWithOptions_reason(opts, &why))
}

pub fn end(t: Token) {
  unsafe { NSProcessInfo::processInfo().endActivity(&t.0) };
}
