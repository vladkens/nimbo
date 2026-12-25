// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What the app and its input method say to each other ([super]), and how the input method tells
//! that a field showed the text ([judge]): a request is a message id and the text, an answer is
//! lines of `key=value`, which a later version may add to (an unknown key is skipped).

use super::Client;

/// What the app asks the input method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request<'a> {
  /// Type the text into the focused field.
  Insert(&'a str),
  /// Which app's field has the focus.
  Client,
}

impl<'a> Request<'a> {
  /// Its message id and data.
  pub fn encode(self) -> (i32, &'a [u8]) {
    match self {
      Self::Insert(text) => (1, text.as_bytes()),
      Self::Client => (2, b""),
    }
  }

  /// The request in a message; `None` for an id or text it doesn't know.
  pub fn decode(id: i32, data: &'a [u8]) -> Option<Self> {
    match id {
      1 => std::str::from_utf8(data).ok().map(Self::Insert),
      2 => Some(Self::Client),
      _ => None,
    }
  }
}

/// What the input method answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reply {
  /// Inserted; `confirmed` when the field showed it.
  Inserted { client: Client, confirmed: bool },
  /// Inserted, and the field never showed it.
  Lost(Client),
  /// No field has the focus for it.
  NoClient,
  /// The focused field's app, for [Request::Client].
  Client(Client),
}

impl Reply {
  /// Its lines, then `trace` (what the probes saw, for a person reading it: `None` skips it).
  pub fn encode(&self, trace: Option<&str>) -> String {
    let client = |c: &Client| format!("client={}\nsecure={}\n", c.bundle_id, u8::from(c.secure));
    let mut out = match self {
      Self::Inserted { client: c, confirmed } => {
        format!("outcome=inserted\nconfirmed={}\n{}", u8::from(*confirmed), client(c))
      }
      Self::Lost(c) => format!("outcome=lost\n{}", client(c)),
      Self::NoClient => "outcome=no-client\n".into(),
      Self::Client(c) => format!("outcome=client\n{}", client(c)),
    };
    if let Some(trace) = trace {
      out += &format!("trace={}\n", trace.replace('\n', " "));
    }

    out
  }

  /// The answer in `text`; `None` when it isn't one.
  pub fn decode(text: &str) -> Option<Self> {
    let get = |key: &str| {
      let mut lines = text.lines().filter_map(|l| l.split_once('='));
      lines.find(|(k, _)| *k == key).map(|(_, v)| v)
    };
    let client = || {
      let secure = get("secure")? == "1";
      Some(Client { bundle_id: get("client")?.to_string(), secure })
    };
    match get("outcome")? {
      "inserted" => Some(Self::Inserted { client: client()?, confirmed: get("confirmed")? == "1" }),
      "lost" => Some(Self::Lost(client()?)),
      "no-client" => Some(Self::NoClient),
      "client" => Some(Self::Client(client()?)),
      _ => None,
    }
  }

  /// The trace the input method added, for a person reading it.
  pub fn trace(text: &str) -> Option<&str> {
    text.lines().find_map(|l| l.strip_prefix("trace="))
  }
}

/// What a field tells of its text at one moment, in UTF-16 units: its selection (`None` when it
/// has none to tell) and its length (`None` likewise; Safari's web pages say 0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Probe {
  pub selection: Option<(usize, usize)>,
  pub length: Option<usize>,
}

impl Probe {
  /// It tells nothing that could move: no selection, no length past 0.
  pub fn blind(self) -> bool {
    self.selection.is_none() && self.length.unwrap_or(0) == 0
  }
}

/// What a field shows of an insert of `n` UTF-16 units, from `before` it to `now`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
  /// The caret moved past the text, or the length grew by it (less what the selection held).
  Yes,
  /// Not yet; maybe never.
  NotYet,
  /// The field told nothing before the insert: nothing to compare.
  Blind,
}

/// Whether the field shows the insert: the caret `n` past where the selection began, or the
/// length grown by `n` less the selection it replaced. A field that turns a newline into a space
/// moves the same, so both count; one that changed the text otherwise (dropped half) doesn't.
pub(crate) fn judge(before: Probe, now: Probe, n: usize) -> Shown {
  if before.blind() {
    return Shown::Blind;
  }

  if n == 0 {
    return Shown::Yes;
  }

  let caret = match (before.selection, now.selection) {
    (Some((at, _)), Some((then, 0))) => then == at + n,
    _ => false,
  };
  let replaced = before.selection.map_or(0, |(_, len)| len);
  let grown = match (before.length, now.length) {
    (Some(was), Some(is)) => is != was && is + replaced == was + n,
    _ => false,
  };
  if caret || grown { Shown::Yes } else { Shown::NotYet }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn probe(selection: Option<(usize, usize)>, length: Option<usize>) -> Probe {
    Probe { selection, length }
  }

  #[test]
  fn requests_round_trip() {
    for r in [Request::Insert("héllo\nworld"), Request::Insert(""), Request::Client] {
      let (id, data) = r.encode();
      assert_eq!(Request::decode(id, data), Some(r));
    }
    assert_eq!(Request::decode(1, &[0xff, 0xfe]), None, "not UTF-8");
    assert_eq!(Request::decode(9, b""), None, "unknown");
  }

  #[test]
  fn replies_round_trip_and_skip_what_they_dont_know() {
    let c = Client { bundle_id: "com.apple.Safari".into(), secure: true };
    let replies = [
      Reply::Inserted { client: c.clone(), confirmed: true },
      Reply::Inserted { client: c.clone(), confirmed: false },
      Reply::Lost(c.clone()),
      Reply::NoClient,
      Reply::Client(c),
    ];
    for r in replies {
      let text = r.encode(Some("sel 3+0 -> 8+0\nlen 0"));
      assert_eq!(Reply::decode(&text), Some(r.clone()), "{text}");
      assert_eq!(Reply::trace(&text), Some("sel 3+0 -> 8+0 len 0"));
      assert_eq!(Reply::decode(&format!("later=1\n{}", r.encode(None))), Some(r));
    }
    assert_eq!(Reply::decode("outcome=inserted\n"), None, "no client");
    assert_eq!(Reply::decode("outcome=what\n"), None);
    assert_eq!(Reply::decode(""), None);
  }

  #[test]
  fn the_caret_past_the_text_shows_it() {
    let before = probe(Some((3, 0)), Some(10));
    assert_eq!(judge(before, probe(Some((3, 0)), Some(10)), 5), Shown::NotYet);
    assert_eq!(judge(before, probe(Some((8, 0)), Some(15)), 5), Shown::Yes);
    // Safari's web pages: the length stays 0, the caret moves later than the insert returns.
    let page = probe(Some((0, 0)), Some(0));
    assert_eq!(judge(page, page, 5), Shown::NotYet);
    assert_eq!(judge(page, probe(Some((5, 0)), Some(0)), 5), Shown::Yes);
    // A selection replaced: the caret lands past the text from where it began.
    let selected = probe(Some((2, 4)), Some(10));
    assert_eq!(judge(selected, probe(Some((7, 0)), Some(11)), 5), Shown::Yes);
    assert_eq!(judge(selected, probe(Some((7, 0)), None), 5), Shown::Yes);
    // Text still selected after it is no caret: an app that selected the insert didn't place it.
    assert_eq!(judge(before, probe(Some((8, 2)), Some(10)), 5), Shown::NotYet);
  }

  #[test]
  fn the_length_grown_by_the_text_shows_it() {
    let before = probe(None, Some(10));
    assert_eq!(judge(before, probe(None, Some(15)), 5), Shown::Yes);
    assert_eq!(judge(before, probe(None, Some(12)), 5), Shown::NotYet, "half of it");
    let selected = probe(Some((2, 4)), Some(10));
    assert_eq!(judge(selected, probe(Some((2, 4)), Some(11)), 5), Shown::Yes);
    assert_eq!(judge(selected, probe(Some((2, 4)), Some(10)), 4), Shown::NotYet, "unchanged");
  }

  #[test]
  fn a_field_that_tells_nothing_is_blind() {
    assert_eq!(judge(probe(None, None), probe(None, Some(5)), 5), Shown::Blind);
    assert_eq!(judge(probe(None, Some(0)), probe(None, Some(0)), 5), Shown::Blind);
    assert_eq!(judge(probe(Some((0, 0)), Some(0)), probe(Some((0, 0)), Some(0)), 0), Shown::Yes);
  }
}
