//! The stream of one session's output (`GET /v1/sessions/{id}/output`):
//! how a device shows a terminal that runs on the server, as its program
//! writes.
//!
//! ```text
//!   connect ──► retry + `screen` (the bytes that paint the screen as it is, and the count it is painted up to)
//!                 │
//!                 ▼
//!   told that a program wrote (`Shared::fed`) ── gather 4 ms ──► next(watch):
//!                 ▲     `bytes`   what was written since the count the watcher has, 32 KB at most an event
//!                 │     `screen`  again: the watcher fell behind what is kept, or the screen changed size
//!                 │     `ended`   the program ended, and all it wrote was sent; the stream ends
//!                 │     `bye`     the watcher may see it no more, or it is gone; the stream ends
//!                 └──── `: ping`  after 15 s with nothing told
//! ```
//!
//! A watcher is a count (`Watch::seen`) and nothing more: the server keeps
//! no bytes for it. What it has not been sent yet is read from what the
//! app keeps for all watchers together (256 KB a terminal); one that reads
//! slower than that is sent the screen instead of the bytes it missed. So
//! a slow device costs the server no memory, and a fast one gets every
//! byte once, in order.
//!
//! Nothing here runs on a clock but the ping. A stream sleeps until the
//! app says a program wrote (`wake.rs`), so a terminal nobody types into
//! costs nothing; and it then waits 4 ms more before it reads, so a burst
//! of small writes (a screen being redrawn) travels as one event.
//!
//! Whether the watcher may still see is asked at every wake, before
//! anything is read, of the device as the list has it then (`grants.rs`:
//! its grant, or the person's switch when it has none): a
//! stream is cut with `bye` at the first wake after the switch went off,
//! or its device was removed or replaced by a new remote control, and the host wakes every stream when it
//! looked at its documents (`Shared::host_looked`). A switch written by
//! another program, which wakes nobody, cuts the stream at its next wake:
//! the next write, or the ping. No byte is sent past a switch that is off.
//!
//! `next` decides: it is given the watch, whether the watcher may still
//! see, and the app's sessions, and gives back the one thing to send. The
//! `stream` below only waits, calls `next`, and hands the text to actix.

use crate::grants::Wants;
use crate::guard::Caller;
use crate::sessions::Sessions;
use crate::shared::Shared;
use actix_web::rt::time::sleep;
use actix_web::web::{Bytes, Data};
use dry_core::remote::{Code, MOST_WROTE, Output, Over, PING, Painted, Problem, RETRY, Wrote};
use futures_util::Stream;
use futures_util::future::{Either, select};
use futures_util::stream::unfold;
use std::pin::pin;
use std::time::Duration;

/// How long a stream gathers, once told that a program wrote, before it
/// reads what was written.
pub const GATHER: Duration = Duration::from_millis(4);

/// How long nothing is told before a ping is sent.
pub const PING_EVERY: Duration = Duration::from_secs(15);

/// What one watcher was sent so far. Plain data.
#[derive(Clone, Debug, PartialEq)]
pub struct Watch {
    /// The session followed.
    pub id: String,
    /// The count of bytes the watcher has been sent up to.
    pub seen: u64,
    /// The size of the screen the last `screen` event painted.
    pub columns: usize,
    pub lines: usize,
}

/// What one look at the session gives the stream to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    /// Nothing new: wait to be told.
    Wait,
    /// Send this, and look again at once: there may be more.
    Send(Output),
    /// Send this, and end the stream.
    Last(Output),
}

/// The first event of a stream: the screen as it is. Refused when the
/// session has no screen to paint.
pub fn opening(id: &str, sessions: &dyn Sessions) -> Result<(Output, Watch), Problem> {
    let painted = sessions.painted(id)?;
    let watch = Watch { id: id.to_string(), seen: painted.seq, columns: painted.columns, lines: painted.lines };
    Ok((Output::Screen(painted), watch))
}

/// One look: the one thing to send now, and the watch noting it. `allowed`
/// is whether the watcher may still see the session, asked just now.
pub fn next(watch: &mut Watch, allowed: Result<(), Problem>, sessions: &dyn Sessions) -> Next {
    if let Err(refused) = allowed {
        return Next::Last(Output::Bye(refused));
    }
    let Some(followed) = sessions.follow(&watch.id, watch.seen, MOST_WROTE) else {
        let gone = Problem::new(Code::NotFound, format!("{}: its terminal is gone: the session was removed, or the app that ran it closed.", watch.id));
        return Next::Last(Output::Bye(gone));
    };
    // Bytes that are kept no longer, or bytes meant for a screen of
    // another size: the screen as it is now, whole, in their place.
    if followed.lost || (followed.columns, followed.lines) != (watch.columns, watch.lines) {
        return match sessions.painted(&watch.id) {
            Ok(painted) => {
                noted(watch, &painted);
                Next::Send(Output::Screen(painted))
            }
            Err(problem) => Next::Last(Output::Bye(problem)),
        };
    }
    if !followed.bytes.is_empty() {
        watch.seen = followed.at;
        return Next::Send(Output::Bytes(Wrote { seq: followed.at, bytes: followed.bytes }));
    }
    // Ended, and every byte it wrote was sent.
    if followed.ended && watch.seen == followed.fed {
        return Next::Last(Output::Ended(Over { seq: watch.seen }));
    }
    Next::Wait
}

/// The watch after a `screen` event: at the count it painted up to, for
/// the size it painted.
fn noted(watch: &mut Watch, painted: &Painted) {
    (watch.seen, watch.columns, watch.lines) = (painted.seq, painted.columns, painted.lines);
}

/// What the stream carries from one chunk to the next.
struct StreamState {
    shared: Data<Shared>,
    /// Who watches: asked at every wake whether they still may.
    caller: Caller,
    watch: Watch,
    /// The opening text (`retry` and the first `screen`), until it is sent.
    opening: Option<String>,
    /// The last event was sent: the stream ends.
    over: bool,
}

/// The stream of one session's output for one watcher, as actix sends it.
/// Refused when the session has no screen. A watcher that goes away simply
/// stops being read; actix then drops the stream.
pub fn stream(shared: Data<Shared>, caller: Caller, id: String) -> Result<impl Stream<Item = Result<Bytes, actix_web::Error>>, Problem> {
    let (screen, watch) = opening(&id, shared.sessions.as_ref())?;
    let opening = format!("{RETRY}{}", screen.frame());
    let first = StreamState { shared, caller, watch, opening: Some(opening), over: false };
    // (`unfold`: a stream made by calling `next_chunk` again and again, each
    // time with the state the last call handed back, until it gives `None`.)
    Ok(unfold(first, next_chunk))
}

/// Whether the watcher may still see the session: a local program
/// always; a device that is still paired, by its grant, or without one
/// while the person's switch is on. The device is read again from the
/// list by the hash of its token, so one removed, replaced by a new remote
/// control, or given another grant since the stream opened is judged as
/// it stands now.
fn allowed(shared: &Shared, caller: &Caller) -> Result<(), Problem> {
    let Caller::Device(opened_by) = caller else { return Ok(()) };
    let Some(now) = shared.devices.find(&opened_by.hash) else {
        return Err(Problem::new(Code::NotPaired, "This device was removed on the server."));
    };
    shared.asks(&now, Wants::SeeSessions)
}

/// The stream's next chunk: look, and say what there is; else wait to be
/// told that something was written, and look again.
async fn next_chunk(mut state: StreamState) -> Option<(Result<Bytes, actix_web::Error>, StreamState)> {
    // (`take`: the opening text, leaving `None` in its place, so it is sent once.)
    if let Some(opening) = state.opening.take() {
        return Some((Ok(Bytes::from(opening)), state));
    }
    if state.over {
        return None;
    }
    loop {
        // The count is read before the look, so what is written between
        // the look and the wait ends the wait at once.
        let told = state.shared.fed.count();
        let may = allowed(&state.shared, &state.caller);
        match next(&mut state.watch, may, state.shared.sessions.as_ref()) {
            Next::Wait => {}
            Next::Send(output) => return Some((Ok(Bytes::from(output.frame())), state)),
            Next::Last(output) => {
                state.over = true;
                return Some((Ok(Bytes::from(output.frame())), state));
            }
        }
        // (`select`: whichever comes first; `pin!` keeps both in place
        // while they are looked at.)
        match select(pin!(state.shared.fed.told_since(told)), pin!(sleep(PING_EVERY))).await {
            Either::Left(_) => sleep(GATHER).await,
            Either::Right(_) => return Some((Ok(Bytes::from(PING)), state)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::fixture::{ID, Scripted};
    use dry_core::remote::May;
    use dry_core::terminal::Screen;
    use std::sync::Arc;

    /// A screen as a watcher keeps it: what each event sent does to it.
    struct Watcher {
        screen: Screen,
        seen: u64,
    }

    impl Watcher {
        fn new() -> Watcher {
            Watcher { screen: Screen::new(1, 1), seen: 0 }
        }

        fn take(&mut self, output: &Output) {
            match output {
                Output::Screen(painted) => {
                    self.screen = Screen::new(painted.columns, painted.lines);
                    self.screen.write(&painted.repaint);
                    self.seen = painted.seq;
                }
                Output::Bytes(wrote) => {
                    assert_eq!(wrote.seq, self.seen + wrote.bytes.len() as u64, "bytes follow those before, with none missing");
                    self.screen.write(&wrote.bytes);
                    self.seen = wrote.seq;
                }
                Output::Ended(_) | Output::Bye(_) => {}
            }
        }
    }

    /// Look again and again, giving each event to the watcher, until there
    /// is nothing more to send; the events sent.
    fn drain(watch: &mut Watch, scripted: &Arc<Scripted>, watcher: &mut Watcher) -> Vec<Output> {
        let mut sent = Vec::new();
        loop {
            match next(watch, Ok(()), scripted) {
                Next::Wait => return sent,
                Next::Send(output) => {
                    watcher.take(&output);
                    sent.push(output);
                }
                Next::Last(output) => {
                    sent.push(output);
                    return sent;
                }
            }
        }
    }

    fn opened(scripted: &Arc<Scripted>) -> (Watch, Watcher) {
        let (screen, watch) = opening(ID, scripted).unwrap();
        let mut watcher = Watcher::new();
        watcher.take(&screen);
        (watch, watcher)
    }

    #[test]
    fn a_stream_starts_with_the_screen_and_then_carries_what_is_written() {
        let scripted = Arc::new(Scripted::new());
        scripted.writes(b"$ ls\r\n\x1b[1mdocs\x1b[0m\r\n$ ");
        let (mut watch, mut watcher) = opened(&scripted);
        assert_eq!(watcher.screen.text(), "$ ls\ndocs\n$");
        assert_eq!((watch.seen, watch.columns, watch.lines), (22, 20, 4));
        assert_eq!(next(&mut watch, Ok(()), &scripted), Next::Wait, "nothing written since");

        scripted.writes(b"echo hi\r\nhi\r\n$ ");
        let sent = drain(&mut watch, &scripted, &mut watcher);
        assert_eq!(sent, [Output::Bytes(Wrote { seq: 37, bytes: b"echo hi\r\nhi\r\n$ ".to_vec() })]);
        assert_eq!(watcher.screen.text(), scripted.text());
        assert_eq!(next(&mut watch, Ok(()), &scripted), Next::Wait, "sent once");
    }

    #[test]
    fn what_is_written_travels_32_kb_at_most_an_event_in_order() {
        let scripted = Arc::new(Scripted::new());
        let (mut watch, mut watcher) = opened(&scripted);
        let written: Vec<u8> = (0..MOST_WROTE * 2 + 10).map(|at| b'a' + (at % 26) as u8).collect();
        scripted.writes(&written);
        let sent = drain(&mut watch, &scripted, &mut watcher);
        let sizes: Vec<usize> = sent.iter().map(|output| if let Output::Bytes(wrote) = output { wrote.bytes.len() } else { 0 }).collect();
        assert_eq!(sizes, [MOST_WROTE, MOST_WROTE, 10]);
        let joined: Vec<u8> = sent.iter().flat_map(|output| if let Output::Bytes(wrote) = output { wrote.bytes.clone() } else { Vec::new() }).collect();
        assert_eq!(joined, written);
        assert_eq!(watcher.screen.text(), scripted.text());
    }

    #[test]
    fn a_watcher_behind_what_is_kept_gets_the_screen_again_and_not_the_bytes() {
        let scripted = Arc::new(Scripted::new());
        scripted.writes(b"first\r\n");
        let (mut watch, mut watcher) = opened(&scripted);
        scripted.writes(b"missed\r\n");
        scripted.writes(b"kept");
        // The app let go of everything up to the last four bytes.
        scripted.change(|state| state.let_go = state.fed.len() - 4);
        let sent = drain(&mut watch, &scripted, &mut watcher);
        assert!(matches!(sent.as_slice(), [Output::Screen(painted)] if painted.seq == 19), "{sent:?}");
        assert_eq!(watcher.screen.text(), "first\nmissed\nkept");
        // From there on, bytes again.
        scripted.writes(b"!");
        assert_eq!(drain(&mut watch, &scripted, &mut watcher), [Output::Bytes(Wrote { seq: 20, bytes: b"!".to_vec() })]);
        assert_eq!(watcher.screen.text(), scripted.text());
    }

    #[test]
    fn a_screen_of_another_size_is_painted_again_before_any_byte_meant_for_it() {
        let scripted = Arc::new(Scripted::new());
        scripted.writes(b"0123456789abcdefghij");
        let (mut watch, mut watcher) = opened(&scripted);
        scripted.change(|state| state.screen.as_mut().unwrap().resize(10, 6));
        scripted.writes(b"KLM");
        let sent = drain(&mut watch, &scripted, &mut watcher);
        assert!(matches!(sent.as_slice(), [Output::Screen(painted)] if (painted.columns, painted.lines, painted.seq) == (10, 6, 23)), "{sent:?}");
        assert_eq!((watcher.screen.columns(), watcher.screen.lines()), (10, 6));
        assert_eq!(watcher.screen.text(), scripted.text());
    }

    #[test]
    fn a_stream_ends_with_ended_once_all_the_program_wrote_was_sent() {
        let scripted = Arc::new(Scripted::new());
        let (mut watch, mut watcher) = opened(&scripted);
        scripted.writes(b"bye\r\n");
        scripted.change(|state| state.ended = true);
        let sent = drain(&mut watch, &scripted, &mut watcher);
        assert_eq!(sent, [Output::Bytes(Wrote { seq: 5, bytes: b"bye\r\n".to_vec() }), Output::Ended(Over { seq: 5 })]);
        assert_eq!(watcher.screen.text(), "bye");
        // One that ended before anybody watched: its screen, then the end.
        let (mut late, mut watcher) = opened(&scripted);
        assert_eq!(watcher.screen.text(), "bye");
        assert_eq!(drain(&mut late, &scripted, &mut watcher), [Output::Ended(Over { seq: 5 })]);
    }

    #[test]
    fn a_stream_is_cut_with_bye_when_its_watcher_may_see_no_more_and_no_byte_is_sent_past_that() {
        let scripted = Arc::new(Scripted::new());
        let (mut watch, _) = opened(&scripted);
        scripted.writes(b"secret");
        let off = Problem::new(Code::SeeingOff, "Seeing the server's sessions from another device is switched off on the server.");
        let cut = next(&mut watch, Err(off.clone()), &scripted);
        assert_eq!(cut, Next::Last(Output::Bye(off)));
        assert_eq!(watch.seen, 0, "nothing was read for it");
    }

    #[test]
    fn a_session_whose_terminal_is_gone_ends_the_stream_with_bye_and_one_without_a_screen_opens_none() {
        let scripted = Arc::new(Scripted::new());
        let (mut watch, _) = opened(&scripted);
        scripted.change(|state| state.screen = None);
        let Next::Last(Output::Bye(gone)) = next(&mut watch, Ok(()), &scripted) else { panic!("the stream went on") };
        assert_eq!(gone.code, Code::NotFound);
        assert_eq!(opening(ID, &scripted).unwrap_err().code, Code::NotNow);
        assert_eq!(opening("shell-9", &scripted).unwrap_err().code, Code::NotFound);
    }

    /// The real stream, as actix would pull it: woken by a write, not by
    /// a clock, and cut when the person's switch goes off.
    #[test]
    fn the_stream_is_woken_by_a_write_and_cut_when_the_switch_goes_off() {
        use crate::devices::{Device, MemoryDevices};
        use actix_web::rt::time::timeout;
        use dry_core::instances::fixture::Still;
        use dry_core::remote::Reader;
        use futures_util::StreamExt;

        let scripted = Arc::new(Scripted::allowing(May { see_sessions: true, ..May::default() }));
        let devices = Arc::new(MemoryDevices::new());
        let phone = Device { id: "d1".into(), name: "phone".into(), hash: "hash-of-d1".into(), paired: 1, seen: 1, remote: false, grant: None };
        crate::Devices::add(devices.as_ref(), phone.clone()).unwrap();
        let shared = Shared::new("Studio Mac", Arc::new(Still::new(vec![])), devices, Arc::new(crate::Fixed { may_start: false })).with_sessions(Arc::new(Arc::clone(&scripted)));
        let shared = Data::new(shared);
        actix_web::rt::System::new().block_on(async {
            let mut stream = pin!(stream(shared.clone(), Caller::Device(phone), ID.to_string()).unwrap());
            let mut reader = Reader::new();
            let mut read = async |within: Duration| -> Option<Vec<Output>> {
                let chunk = timeout(within, stream.next()).await.ok()??.ok()?;
                Some(reader.feed(&chunk).into_iter().filter_map(|(name, data)| Output::read(&name, &data).unwrap()).collect())
            };
            let first = read(Duration::from_secs(5)).await.unwrap();
            assert!(matches!(first.as_slice(), [Output::Screen(painted)] if painted.seq == 0), "{first:?}");
            // Nothing is written: nothing comes, and no clock makes it look.
            assert_eq!(read(Duration::from_millis(60)).await, None);

            // Written from another thread: it arrives, gathered into one event.
            let writer = Arc::clone(&scripted);
            std::thread::spawn(move || {
                writer.writes(b"it-is-");
                writer.writes(b"42");
            });
            let wrote = read(Duration::from_secs(5)).await.unwrap();
            assert_eq!(wrote, [Output::Bytes(Wrote { seq: 8, bytes: b"it-is-42".to_vec() })]);

            // The person switches seeing off, and the host looks: cut, and
            // what was written meanwhile is not sent.
            scripted.writes(b" secret");
            scripted.state.lock().unwrap().may = May::default();
            shared.host_looked();
            let cut = read(Duration::from_secs(5)).await.unwrap();
            assert!(matches!(cut.as_slice(), [Output::Bye(problem)] if problem.code == Code::SeeingOff), "{cut:?}");
            assert!(timeout(Duration::from_secs(5), stream.next()).await.unwrap().is_none(), "the stream ended");
        });
    }
}
