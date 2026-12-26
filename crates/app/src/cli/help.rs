//! Help: what `dry help` prints, and each command's own `--help`. One list
//! (`ALL`) says of every command its name, how it is called, and what it
//! does in a line; nothing else names a command.
//!
//! ```text
//!   dry help          ──► every command, a line each; the exit codes; what happens with no host
//!   dry help wait     ──► how `wait` is called, and what there is to know about it
//!   dry wait --help   ──► the same
//!   a command called wrong ──► its sentence, and `usage(...)`: the line that says how it is called
//! ```

use dry_core::terminal::keys;

/// One command, as help tells of it.
struct About {
    name: &'static str,
    /// How it is called, on one line.
    usage: &'static str,
    /// What it does, in a line: `dry help` lists these.
    does: &'static str,
    /// What more its own help says. Empty: nothing more.
    more: &'static str,
}

/// Every command, in the order help lists them.
const ALL: &[About] = &[
    About {
        name: "serve",
        usage: "dry serve [--detached]",
        does: "be the host of the state here: run its sessions, instances and server, with no window",
        more: "Runs until Ctrl-C or `dry quit`. With --detached it is left running in the background, and says its process id; what it says goes to state/host.log.",
    },
    About { name: "quit", usage: "dry quit", does: "ask the host to stop, with all it runs", more: "The host may be a `dry serve` or the app's window: either stops its sessions, and a window's app quits." },
    About {
        name: "new",
        usage: "dry new <kind> [--folder <path>] [--json]\n       dry new --engine <name> [--say <words>] [--folder <path>] [--mode <name>] [--json]",
        does: "start a session (shell, claude, codex) or an instance (--engine helper), and print its id",
        more: "A session is a program in a terminal the host runs; its kinds are those the host lists (`dry ls --json`, under `kinds`). It starts in --folder, or in the home folder.\nAn instance is an agent with a run: --engine names its engine (helper, builder, designer, coder, or one of your own from personal/engines or state/engines), --say its first words. Without --say it waits for them (`dry send`). The engine coder is a program with its own tools, claude: it can do here what you can do in a terminal, and dry's folder limits do not hold it. It asks you before it does something; --mode names another of its own ways (acceptEdits, plan, auto).\nOn stdout: the new id, alone. With --json: {\"done\":\"...\",\"id\":\"shell-1\"}.",
    },
    About {
        name: "ls",
        usage: "dry ls [--json]",
        does: "the sessions and the instances, one a line, each with how it stands",
        more: "A line is: id, kind or engine, state, then a session's folder or an instance's last words.\nWith --json: {\"sessions\":[...],\"kinds\":[...],\"instances\":[...]}, each session and instance as the host's own server writes it.",
    },
    About {
        name: "send",
        usage: "dry send <id> <text> [--no-return] [--json]",
        does: "type the text and a Return into a session; say the words to an instance",
        more: "Into a session the text is typed as it is, each line end as a Return, and a Return after it; --no-return types the text alone. Several words are one text. After a lone `--` a text may start with dashes: dry send shell-1 -- --version\nWith --json: {\"done\":\"...\"}.",
    },
    About { name: "key", usage: "dry key <id> <key>... [--json]", does: "press named keys in a session, as enter, tab, esc, up or ctrl-c", more: "" },
    About {
        name: "read",
        usage: "dry read <id> [--lines <n>] [--json]",
        does: "a session's screen as text; an instance's run, turn by turn",
        more: "--lines keeps the last n lines of a screen, or the last n turns of a run.\nWith --json: a session's screen as {\"id\",\"columns\",\"lines\",\"text\",\"ended\",\"seq\"}; an instance as {\"instance\":{...},\"run\":{...}}.",
    },
    About {
        name: "wait",
        usage: "dry wait <id> (--text <text> | --ended | --reply | --quiet <seconds>) [--seconds <n>] [--json]",
        does: "wait until a session shows a text, ends or goes quiet, or an instance replies",
        more: "--text: the session's screen shows the text. --ended: its program ended. --quiet: its screen did not change for that long (25 seconds at most). --reply: the instance's model answered, and it waits for words again.\nWaits --seconds at most (30 when not given). Exit code 0 when it happened, with what happened on stdout; 2 when the time ran out; 1 when it never can (the program ended before the text showed).\nWith --json: {\"waited\":\"matched\",\"text\":\"...\"}, {\"waited\":\"ended\",\"ended\":{\"code\":0}}, {\"waited\":\"quiet\"}, {\"waited\":\"replied\",\"text\":\"...\"} or {\"waited\":\"timed_out\"}.",
    },
    About { name: "stop", usage: "dry stop <id> [--json]", does: "stop a session's program, or an instance's run", more: "A stopped session stays listed, as ended. With --json: {\"done\":\"...\"}." },
    About { name: "rm", usage: "dry rm <id> [--json]", does: "remove a session: its program is ended if it runs, and it leaves the list", more: "With --json: {\"done\":\"...\"}. An instance cannot be removed yet: the app has no tool for it." },
    About {
        name: "follow",
        usage: "dry follow <id> [--json]",
        does: "write what a session's program writes, as it comes, until it ends or Ctrl-C",
        more: "First the screen as it is, then every byte as the program writes it: in a terminal of the session's size it shows the program live. It only reads: nothing typed here reaches the session.\nWith --json: a line per event of the host's stream, {\"event\":\"screen\"|\"bytes\"|\"ended\",\"data\":{...}}, the bytes as base64.",
    },
    About { name: "events", usage: "dry events", does: "follow the host's changes, one JSON line each, until Ctrl-C", more: "A line is {\"event\":\"hello\"|\"session\"|\"session_gone\"|\"instance\"|\"growing\"|\"gone\",\"data\":{...}}: the name and the data of the host's own stream of changes." },
    About {
        name: "pair",
        usage: "dry pair [--qr] [--watch | --control] [--address] [--close] [--json]",
        does: "open a pairing code for a new device, and show it; with --qr, as a QR picture for a phone's camera",
        more: "Opens \"Pair a device\" as the server page's button does: the server is switched on if it was off (it then listens on the home network), and a new code is made. The code works once, for 5 minutes. --close takes it away.\n--watch or --control makes it the code of this machine's one remote control: the phone that pairs with it sees and changes nothing (--watch), or types as you, as powerful as SSH (--control). It is asked of that alone, never of the switches for paired devices, and takes the place of the remote control there was at the moment it pairs. Its link names this machine by its name on the home network (name.local); --address names its address instead.\n--qr prints the link as a QR picture, black on white in any terminal, then waits until a device pairs (exit code 0) or the code is gone (exit code 2). The phone's browser warns once that it does not know this machine; after that first time, a warning means stop.\nWith --json: {\"code\",\"address\",\"check\",\"link\"}, and for a remote control's code \"grant\" and \"until\"; nothing is waited for.",
    },
    About {
        name: "devices",
        usage: "dry devices [--json]\n       dry devices rm <id> [--json]",
        does: "the paired devices, the remote control marked with what it may do; rm removes one",
        more: "With --json: {\"devices\":[{\"id\",\"name\",\"paired\",\"seen\"}]}, the times in seconds since 1970; the remote control also has \"remote\":true and its \"grant\" (watch or control).\n`dry devices rm d1` removes a device: from its next request on the server refuses it, and its open streams end. With --json: {\"done\":\"...\"}. What a device may do is changed with `dry call grant_device '{\"id\":\"d2\",\"grant\":\"watch\"}'`.",
    },
    About {
        name: "web",
        usage: "dry web status [--json]\n       dry web fetch [--json]",
        does: "the page this machine's server answers a phone's browser with: say which is kept, or fetch it once",
        more: "The phone that scans the QR picture of `dry pair --qr` opens a page of this machine's own server: the app, built for a browser. The app does not carry that page; `dry web fetch` fetches it once from the app's published site and keeps it in state/web/.\nfetch: reads the site's web.json (the build's version, the protocol it speaks, and every file's size and SHA-256), then every file; one whose size or hash differs is not kept, and the build is put in place only when all of it is in, so a half fetch is never served and the build kept before stays until then. Each step is said on stderr as it happens; on stdout, what is kept now. About 26 MiB travel, most of it the Linux machine an agent of the page runs its commands in: with Python, and without Bun, whose disk is too large for this. A host that runs here serves the new build from its next request; this command needs none.\nstatus: which page is served, its version and size, or why none: the folder the environment variable DRY_WEB names (for building the page: DRY_WEB=dist), else the build made with this program (the folder web beside it, by scripts/page.sh), else the fetched build, else none. With no host, what one started now would serve.\nThe site fetched from is the app's own, over https; DRY_WEB_FROM names another (plain http only from this machine itself, as http://127.0.0.1:8000/).\nWith --json: {\"done\":\"...\"}.",
    },
    About {
        name: "mission",
        usage: "dry mission new <what you want> [--folder <name>] [--ask] [--fetch] [--beyond]\n       dry mission ls | show <name> [<agent>]\n       dry mission say <name> <words> [--to <agent>] | answer <name> <number> <answer>\n       dry mission stop <name>|every | go-on <name> [--fetch] [--beyond] | open <name> | close <name>",
        does: "a super agent and its team make what you want, feature by feature, until you stop it",
        more: "new: in the mission's folder they may write, run commands and start servers without asking; nothing outside it, nothing sent anywhere, no push. It uses the plan of the model's program until you stop it. --folder: a folder beside the agents' own; one with a GOAL.md goes on with its list. --ask: every command waits for your yes instead. --fetch: it may fetch packages. --beyond: it goes on where the plan is used up, and more is paid for.\nshow: what is wanted, its ideas, who works on what, what it asks, and where this computer cannot hold commands to the folder, why each one asks; with an agent's name, what was said in its chat.\nsay: heard before the next step of whoever it is for. stop: every process it began ends, and it goes on where it was with go-on. open, close: start or end what was made; open says the address it is seen at.\nWith --json: {\"done\":\"...\"}.",
    },
    About {
        name: "call",
        usage: "dry call <tool> ['<json arguments>'] [--json]",
        does: "call one of the app's tools through the host (`dry --tools` lists them)",
        more: "The host calls the tool and looks at once, so what the tool asked for runs. (`dry --call` calls a tool on the files with no host: beside a host, the host does not notice.)\nWith --json: {\"done\":\"...\"}. A tool that refuses: its sentence on stderr, exit code 1.",
    },
    About {
        name: "mcp",
        usage: "dry mcp [--in <folder>] [--config]",
        does: "be an MCP server on stdin and stdout, so an agent's program (claude, codex) can drive dry",
        more: "Speaks the Model Context Protocol, one JSON message a line, until its input ends. It offers these tools: start_session, list, send, key, read, wait, stop, start_instance, save, set, remove. The first eight are each a command of this command line; list and read, given a kind or an address, and the last three are the calls for what the app is made of and keeps (`dry --tools` says more). Each asks the host as a command does, and starts one or refuses with none as that does.\nIt offers nothing that quits the host, pairs a device, changes what the server allows, removes a session, keeps a model or a key, or answers an instance's question: those stay the person's.\n--in <folder>: be the server for the state in that folder, not the one it is started in. An agent starts its servers in a folder of its own choosing, so name yours.\n--config: print what to add to Claude Code's or Codex's settings, with this program's path and the folder, and do nothing else.",
    },
    About { name: "help", usage: "dry help [<command>]", does: "this list, or one command's own help", more: "" },
];

/// What `dry help` says after the list.
const AFTER: &str = "\
--json: every command but serve, quit, events, mcp and help takes it, and then prints one JSON object on stdout,
in the shape the host's own server writes. (follow prints a line for each event; events always does.)
What went wrong is a sentence on stderr, and the exit code says which kind:

  0  done
  1  refused or failed, or called wrong
  2  timed out
  3  no host runs the state here

With no host: new, send, key, wait, mission and call start one in the background (as `dry serve --detached`) and say so
on stderr; every other command refuses, with exit code 3 (but web, which needs none), and so do mission ls, show, stop
and close, which only look or end.

With no command, dry opens its window. Its own flags: --page <name>, --check, --tools, --call <tool> '<json>',
--copy-to database|files. Those work on the files of state/ with no host.
";

/// Every command's name, in the order help lists them.
#[cfg(test)]
pub fn names() -> Vec<&'static str> {
    ALL.iter().map(|about| about.name).collect()
}

fn about(command: &str) -> Option<&'static About> {
    ALL.iter().find(|about| about.name == command)
}

/// The command a word names, as its own name: `None` for any other word.
pub fn name(word: &str) -> Option<&'static str> {
    about(word).map(|about| about.name)
}

/// How a command is called, on a line (two for `new`).
pub fn usage(command: &str) -> &'static str {
    about(command).map(|about| about.usage).unwrap_or("dry help")
}

/// What `dry help` prints.
pub fn all() -> String {
    let mut text = String::from("dry drives a host: the program that runs the sessions, instances and server of the state folder here (./state).\nThe commands, each after `dry`, each with its own --help:\n\n");
    for about in ALL {
        // `new`, `devices` and `web` are called two ways; the list shows each in short.
        let called = match about.name {
            "new" => "dry new <kind> | --engine <name>",
            "devices" => "dry devices [rm <id>]",
            "web" => "dry web status | fetch",
            _ => about.usage,
        };
        let called = called.strip_prefix("dry ").unwrap_or(called).replace(" [--json]", "");
        text.push_str(&format!("  {called}\n      {}\n", about.does));
    }
    text.push('\n');
    text.push_str(AFTER);
    text
}

/// What a command's own help prints.
pub fn of(command: &str) -> String {
    let Some(about) = about(command) else { return all() };
    let mut text = format!("usage: {}\n\n{}.\n", about.usage, capital(about.does));
    if !about.more.is_empty() {
        text.push_str(&format!("\n{}\n", about.more));
    }
    if command == "key" {
        text.push_str(&format!("\nA key is one of: {}.\nThe bytes are those a terminal sends that was asked for nothing: a program that asked for other arrow keys (vim, less) takes these too, as a rule.\nOnly a session has keys. With --json: {{\"done\":\"...\"}}.\n", keys::NAMES));
    }
    text
}

/// A line with its first letter as a capital.
fn capital(line: &str) -> String {
    let mut letters = line.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_lists_every_command_with_one_line_each_and_the_exit_codes() {
        let all = all();
        for about in ALL {
            assert!(all.contains(&format!("\n      {}\n", about.does)), "{} has no line", about.name);
            assert!(!about.does.contains('\n') && !about.does.is_empty(), "{}: one line", about.name);
        }
        for code in ["  0  done", "  1  refused or failed, or called wrong", "  2  timed out", "  3  no host runs the state here"] {
            assert!(all.contains(code), "{code}");
        }
        assert!(all.contains("new, send, key, wait, mission and call start one in the background"));
        assert_eq!(names()[..3], ["serve", "quit", "new"]);
        assert_eq!(names().len(), 19);
    }

    #[test]
    fn each_command_has_its_own_help_starting_with_how_it_is_called() {
        for command in names() {
            let help = of(command);
            assert!(help.starts_with(&format!("usage: dry {command}")), "{help}");
            assert_eq!(name(command), Some(command));
        }
        assert!(of("key").contains("A key is one of: enter, tab, esc"));
        assert!(of("wait").contains("Exit code 0 when it happened"));
        assert_eq!(name("frobnicate"), None);
        assert_eq!(usage("quit"), "dry quit");
    }
}
