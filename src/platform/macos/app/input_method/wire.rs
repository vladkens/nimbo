// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What the app and its input method say to each other ([crate::input_method]) over a Unix socket
//! in the user's temporary folder ([socket_name]), each side checking first that the other is
//! signed as it is ([trusts]); and how the input method tells that a field showed the text
//! ([judge]). A request is a kind, its length and the text; an answer is its length and lines of
//! `key=value`, which a later version may add to (an unknown key is skipped).

use std::io::{self, Read, Write};

use crate::input_method::Client;

/// The most a request or an answer may carry.
const MAX: usize = 1 << 20;

/// The socket's file name for input method `id`, short enough for a socket's path (104 bytes)
/// under any temporary folder: a hash of the id.
pub(crate) fn socket_name(id: &str) -> String {
  let hash = id
    .bytes()
    .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
  format!("nimbo-im-{hash:016x}.sock")
}

/// Writes `kind` and `data` as one frame: the kind, the length as 4 bytes little-endian, the data.
pub(crate) fn write_frame(to: &mut impl Write, kind: u8, data: &[u8]) -> io::Result<()> {
  let len = u32::try_from(data.len()).ok().filter(|&l| l as usize <= MAX);
  let len = len.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "too long"))?;
  let mut frame = Vec::with_capacity(5 + data.len());
  frame.push(kind);
  frame.extend_from_slice(&len.to_le_bytes());
  frame.extend_from_slice(data);
  to.write_all(&frame)
}

/// Reads one frame [write_frame] wrote: its kind and data.
pub(crate) fn read_frame(from: &mut impl Read) -> io::Result<(u8, Vec<u8>)> {
  let mut head = [0; 5];
  from.read_exact(&mut head)?;
  let len = u32::from_le_bytes([head[1], head[2], head[3], head[4]]) as usize;
  if len > MAX {
    return Err(io::Error::new(io::ErrorKind::InvalidData, "too long"));
  }

  let mut data = vec![0; len];
  from.read_exact(&mut data)?;
  Ok((head[0], data))
}

/// Who signed a process: its Team ID (`None` ad hoc or unsigned), its signing identifier (a
/// bundle's id), whether it runs with the hardened runtime, and whether another process can put
/// code into it (an entitlement that lets `DYLD_` variables in, or a debugger attach).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Signer {
  pub team: Option<String>,
  pub id: String,
  pub hardened: bool,
  pub injectable: bool,
}

/// Whether a process signed by `ours` talks to one signed by `theirs` (and, when given, with that
/// identifier): the same Team ID, the hardened runtime, nothing that lets code in. An ad hoc
/// build (no team: a developer's) trusts any; nothing else is ever trusted by a signed one.
pub(crate) fn trusts(ours: &Signer, theirs: &Signer, id: Option<&str>) -> Result<(), String> {
  let Some(team) = &ours.team else { return Ok(()) };
  if theirs.team.as_ref() != Some(team) {
    let them = theirs.team.as_deref().unwrap_or("no team");
    return Err(format!("{} is signed by {them}, not {team}", theirs.id));
  }

  match id {
    Some(id) if theirs.id != id => Err(format!("{} is not {id}", theirs.id)),
    _ if !theirs.hardened => Err(format!("{} has no hardened runtime", theirs.id)),
    _ if theirs.injectable => Err(format!("{} lets other code in", theirs.id)),
    _ => Ok(()),
  }
}

/// What the app asks the input method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Request<'a> {
  /// Type the text into the focused field.
  Insert(&'a str),
  /// Which app's field has the focus.
  Client,
}

impl<'a> Request<'a> {
  /// Its kind and data.
  pub fn encode(self) -> (u8, &'a [u8]) {
    match self {
      Self::Insert(text) => (1, text.as_bytes()),
      Self::Client => (2, b""),
    }
  }

  /// The request in a message; `None` for a kind or text it doesn't know.
  pub fn decode(id: u8, data: &'a [u8]) -> Option<Self> {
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
  /// The asker isn't signed as the input method is: nothing was done.
  Untrusted(String),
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
      Self::Untrusted(why) => format!("outcome=untrusted\nwhy={}\n", why.replace('\n', " ")),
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
      "untrusted" => Some(Self::Untrusted(get("why").unwrap_or_default().to_string())),
      _ => None,
    }
  }

  /// The trace the input method added, for a person reading it.
  pub fn trace(text: &str) -> Option<&str> {
    text.lines().find_map(|l| l.strip_prefix("trace="))
  }
}

/// What a field tells of its text at one moment, in UTF-16 units: its selection (`None` when it
/// has none to tell) and its length (`None` likewise, the 2147483647 a dead session answers;
/// Safari's web pages say 0).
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

  /// Neither a selection nor a length: macOS's session to the field isn't live (a page Safari
  /// just opened, its field focused with no click yet; Chrome's password fields), and an insert
  /// there is lost.
  pub fn dead(self) -> bool {
    self.selection.is_none() && self.length.is_none()
  }
}

/// What a field shows of an insert of `n` UTF-16 units, from `before` it to `now`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
  /// The caret moved past the text, or the length grew by it (less what the selection held).
  Yes,
  /// Something moved, not by the text: the field took part of it (a length limit) or changed it.
  Changed,
  /// Nothing moved yet; maybe never.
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

  match (caret || grown, now == before) {
    (true, _) => Shown::Yes,
    (false, false) => Shown::Changed,
    (false, true) => Shown::NotYet,
  }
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
      Reply::Untrusted("x is signed by no team, not T".into()),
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
    assert_eq!(judge(before, probe(Some((8, 2)), Some(10)), 5), Shown::Changed);
  }

  #[test]
  fn the_length_grown_by_the_text_shows_it() {
    let before = probe(None, Some(10));
    assert_eq!(judge(before, probe(None, Some(15)), 5), Shown::Yes);
    assert_eq!(judge(before, probe(None, Some(12)), 5), Shown::Changed, "a part of it");
    let selected = probe(Some((2, 4)), Some(10));
    assert_eq!(judge(selected, probe(Some((2, 4)), Some(11)), 5), Shown::Yes);
    assert_eq!(judge(selected, probe(Some((2, 4)), Some(10)), 4), Shown::NotYet, "unchanged");
  }

  #[test]
  fn frames_round_trip_and_refuse_a_huge_one() {
    let mut buf = Vec::new();
    write_frame(&mut buf, 1, "héllo".as_bytes()).unwrap();
    write_frame(&mut buf, 2, b"").unwrap();
    let mut r = &buf[..];
    assert_eq!(read_frame(&mut r).unwrap(), (1, "héllo".as_bytes().to_vec()));
    assert_eq!(read_frame(&mut r).unwrap(), (2, vec![]));
    assert_eq!(read_frame(&mut r).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    let huge = [9, 0xff, 0xff, 0xff, 0x7f];
    assert_eq!(read_frame(&mut &huge[..]).unwrap_err().kind(), io::ErrorKind::InvalidData);
    let too_long = vec![0; MAX + 1];
    assert!(write_frame(&mut Vec::new(), 1, &too_long).is_err());
  }

  #[test]
  fn socket_names_are_short_and_apart() {
    let a = socket_name("com.example.inputmethod.a");
    assert_eq!(a, socket_name("com.example.inputmethod.a"));
    assert_ne!(a, socket_name("com.example.inputmethod.b"));
    assert_eq!(a.len(), socket_name(&"x".repeat(300)).len());
    assert!(a.len() < 40, "{a}");
  }

  #[test]
  fn only_the_same_team_is_trusted() {
    let signer = |team: Option<&str>, id: &str| Signer {
      team: team.map(Into::into),
      id: id.into(),
      hardened: true,
      injectable: false,
    };

    let app = signer(Some("TEAM1"), "com.example.app");
    let im = signer(Some("TEAM1"), "com.example.inputmethod.app");
    assert_eq!(trusts(&im, &app, None), Ok(()));
    assert_eq!(trusts(&app, &im, Some("com.example.inputmethod.app")), Ok(()));
    assert!(trusts(&app, &im, Some("com.example.inputmethod.other")).is_err(), "another id");
    assert!(trusts(&im, &signer(Some("TEAM2"), "x"), None).is_err(), "another team");
    assert!(trusts(&im, &signer(None, "x"), None).is_err(), "ad hoc");

    let soft = Signer { hardened: false, ..app.clone() };
    assert!(trusts(&im, &soft, None).unwrap_err().contains("hardened"));
    let open = Signer { injectable: true, ..app.clone() };
    assert!(trusts(&im, &open, None).unwrap_err().contains("other code"));
    // A developer's ad hoc build trusts any.
    assert_eq!(trusts(&signer(None, "x"), &signer(Some("TEAM2"), "y"), Some("z")), Ok(()));
  }

  #[test]
  fn a_dead_session_tells_neither_a_selection_nor_a_length() {
    assert!(probe(None, None).dead());
    assert!(!probe(None, Some(0)).dead() && !probe(Some((0, 0)), None).dead());
  }

  #[test]
  fn a_field_that_tells_nothing_is_blind() {
    assert_eq!(judge(probe(None, None), probe(None, Some(5)), 5), Shown::Blind);
    assert_eq!(judge(probe(None, Some(0)), probe(None, Some(0)), 5), Shown::Blind);
    assert_eq!(judge(probe(Some((0, 0)), Some(0)), probe(Some((0, 0)), Some(0)), 0), Shown::Yes);
  }
}
