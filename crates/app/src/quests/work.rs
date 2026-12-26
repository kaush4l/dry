//! work.rs: what a mission made, to be looked at, and what it runs.

use chat::mission::Mission;
use dry_core::ui::word;

use super::log::cut;
use super::missions::{Line, Page};
use crate::tasks::some;

/// The last picture that was taken of it, and the way to open it. (A page of another program is not shown in this
/// window: its own browser holds it apart from the app.)
pub fn preview(page: &Page, mission: &Mission) -> Vec<Line> {
    let picture = page.around.picture(mission);
    let has_picture = picture.is_some();
    let mut lines = vec![picture.map(|(source, about)| some([("picture", Some(source)), ("picture-about", Some(about))])).unwrap_or_default()];
    let address = mission.port.map(|port| format!("http://127.0.0.1:{port}/"));
    let can_open = !mission.opens.is_empty();
    let says = match (&address, mission.is_open, can_open) {
        (Some(address), ..) => page.say.fill(word::QUESTS_IT_RUNS_AT, &[("address", address)]),
        (None, true, _) => page.say(word::QUESTS_IT_STARTS),
        (None, false, true) => page.say(word::QUESTS_IT_CAN_OPEN),
        (None, false, false) => page.say(word::QUESTS_NOT_SAID_HOW),
    };
    lines.push(some([("quiet", Some(says))]));
    lines.push(some([
        ("link", address.as_ref().map(|_| page.say(word::QUESTS_IN_YOUR_BROWSER))),
        ("address", address.clone()),
        ("run", (can_open && !mission.is_open).then(|| page.say(word::QUESTS_MISSION_RUN))),
        ("end", mission.is_open.then(|| page.say(word::QUESTS_MISSION_END))),
    ]));
    if can_open {
        lines.push(some([("code", Some(format!("$ {}", mission.opens)))]));
    }
    if !has_picture {
        lines.push(some([("quiet", Some(page.say(word::QUESTS_NO_PICTURE)))]));
    }
    lines
}

/// Each program it started: whether it runs, where it answers, and the last it wrote.
pub fn terminal(page: &Page, mission: &Mission) -> Vec<Line> {
    let runs = page.around.runs(mission);
    if runs.is_empty() {
        return vec![some([("quiet", Some(page.say(word::QUESTS_NOTHING_RUNS)))])];
    }
    runs.iter().flat_map(|run| {
        let is_over = run.state == "ended";
        let ports = run.ports.iter().map(|port| page.say.fill(word::QUESTS_PORT, &[("port", &port.to_string())])).collect::<Vec<_>>().join(", ");
        let stands = match (run.state.as_str(), run.code) {
            ("ended", Some(code)) => format!("exit {code}"),
            ("ended", None) => page.say(word::QUESTS_HAS_ENDED),
            ("suspended", _) => page.say(word::QUESTS_IS_HELD),
            _ if ports.is_empty() => page.say(word::QUESTS_IT_RUNS),
            _ => ports,
        };
        let sign = match (is_over, run.code) {
            (true, Some(0) | None) => "left",
            (true, Some(_)) => "failed",
            _ if run.state == "suspended" => "waits",
            _ => "now",
        };
        let wrote = if run.last.is_empty() { String::new() } else { format!("\n{}", cut(page, &run.last.join("\n"))) };
        [
            some([("event", Some(run.name.clone())), ("sign", Some(sign.into())), ("at", Some(stands)), ("stop", (!is_over).then(|| page.say(word::QUESTS_STOP))), ("name", Some(run.name.clone())), ("folder", Some(run.folder.clone()))]),
            some([("code", Some(format!("$ {}{wrote}", run.command)))]),
        ]
    }).collect()
}
