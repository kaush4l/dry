//! preview.rs: the artifact `preview`: what a server in the machine shows, seen as in a browser. The
//! agent opens a page of the app it runs, presses and fills in what is on it, and each time gets the
//! page's words, its errors and a picture back.
//!
//! ```text
//! terminal.start(web, …)  ─► a server on $PORT, the port of its folder
//! preview.look(/, 390)    ─► Work::Preview ─► the page as a phone shows it: words, errors, picture
//! preview.press(Add)      ─► Work::Press   ─► the same page after it
//! ```

use std::sync::Arc;

use engine::format::block;
use engine::inference::Asked;
use engine::tool::{Artifact, Call, Live, Part, Tool};
use engine::{Picture, Said};
use serde::Deserialize;

use crate::desk::{Target, Work, parts, unquoted};
use crate::folder::Home;
use crate::machine::Machine;

/// What the machine answers: `words` say all there is to know of the page.
#[derive(Debug, Deserialize)]
struct Seen {
    words: String,
    /// `data:image/png;base64,…`; none when no picture could be taken, and then the words say so.
    #[serde(default)]
    picture: Option<String>,
}

/// What a server in the agent's folder shows. In the sandbox a browser draws it; on the computer there
/// is none to ask, so an agent gets the page's text, and hears what it cannot see.
pub(crate) fn artifact(home: &Home) -> Artifact {
    let parts = vec![
        tool(home, "look", "Opens a page of the app you run and shows it: look(/) as wide as a desk's screen, look(/, 390) as a phone. When you run several servers, name the port: look(:8001/).", &["path", "width"], looked),
        tool(home, "press", "Presses a button, link or box on that page, by its words or a CSS selector: press(Add), press(#add).", &["what"], |input| match unquoted(input).trim() {
            "" => Err("say what to press: press(Add)".to_string()),
            what => Ok(Work::Press { folder: String::new(), on: target(what) }),
        }),
        tool(home, "fill", "Fills in a field on that page, by its label or a CSS selector: fill(#name, Read a book).", &["what", "text"], |input| {
            let [what, text] = parts(input, "fill(#name, Read a book)")?;
            Ok(Work::Fill { folder: String::new(), on: target(&what.text), text: text.lines() })
        }),
    ];
    Artifact { name: "preview".into(), description: about(home), parts, context: Some(Arc::new(Shows(home.clone()))) }
}

/// Of the machine it works in now.
fn about(home: &Home) -> String {
    let drawn = "Shows the app that you run with terminal.start as a browser does: its text, its errors, and a picture you see with your next prompt. Nothing reloads there by itself, for it has no WebSockets: look again after an edit.";
    let fetched = "Asks the app that you run with terminal.start for a page and gives you its text, as its server sent it. No browser draws it for you on this computer: no script runs, you see no picture and no errors of the page, and press and fill cannot work. What you could not see, tell the person, who can open it in their own browser.";
    if home.machine() == Machine::Computer { fetched } else { drawn }.to_string()
}

/// Says nothing in # Context: only what it is differs, by the place.
struct Shows(Home);

impl Live for Shows {
    fn missing(&self) -> Option<String> {
        self.0.refused().err()
    }

    fn context(&self) -> String {
        String::new()
    }

    fn description(&self) -> Option<String> {
        Some(about(&self.0))
    }
}

fn tool(home: &Home, name: &str, description: &str, args: &[&str], work: fn(&str) -> Result<Work, String>) -> Part {
    let home = home.clone();
    let call: Call = Arc::new(move |input| match work(input) {
        Ok(work) => Box::pin(seen(home.ask(in_folder(work, home.folder())))),
        Err(why) => Box::pin(async move { Err(why) }),
    });
    Part::Tool(Tool { name: name.into(), description: description.into(), args: args.iter().map(|arg| arg.to_string()).collect(), call })
}

/// Which folder it is, only the engine's own `Home` knows.
fn in_folder(work: Work, folder: String) -> Work {
    match work {
        Work::Preview { port, path, width, .. } => Work::Preview { folder, port, path, width },
        Work::Press { on, .. } => Work::Press { folder, on },
        Work::Fill { on, text, .. } => Work::Fill { folder, on, text },
        other => other,
    }
}

/// The answer to one of these, as the model gets it: the words, and the picture beside them.
async fn seen(asked: Asked<'static, Result<Said, String>>) -> Result<Said, String> {
    let answer = asked.await?;
    let seen: Seen = serde_json::from_str(&answer.words).map_err(|problem| format!("what the machine said of the page could not be read: {problem}"))?;
    Ok(Said { words: seen.words, picture: seen.picture.map(|address| Picture { address }) })
}

fn target(what: &str) -> Target {
    let what = what.trim();
    if what.starts_with(['#', '.', '[']) { Target::Selector(what.to_string()) } else { Target::Words(what.to_string()) }
}

/// `/`, `/ , 390`, `index.html`, `:8001/a`, or a whole address: only its port and path count.
fn looked(input: &str) -> Result<Work, String> {
    let given = block::parts(input, 2).map_err(|problem| problem.to_string())?;
    let written = given[0].text.trim();
    let width = match given.get(1).map(|width| width.text.trim().trim_end_matches("px").trim()).filter(|width| !width.is_empty()) {
        Some(width) => Some(width.parse::<u32>().map_err(|_| format!("{width}: a width is a number of px: look(/, 390)"))?),
        None => None,
    };
    let address = written.split_once("://").map_or(written, |(_, address)| address);
    let (host, path) = address.split_once('/').map_or((address, ""), |(host, path)| (host, path));
    let port = host.rsplit_once(':').map(|(_, port)| port.parse::<u16>().map_err(|_| format!("{port}: not a port"))).transpose()?;
    // With neither an address nor a port before it, all of it is the path: `index.html`, `css/a.css`.
    let is_path = port.is_none() && !written.contains("://");
    let path = if is_path { written.trim_start_matches('/') } else { path };
    Ok(Work::Preview { folder: String::new(), port, path: Some(format!("/{path}")), width })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_named_by_its_path_with_or_without_an_address() {
        let work = |port, path: &str, width| Ok(Work::Preview { folder: String::new(), port, path: Some(path.into()), width });
        assert_eq!(looked(""), work(None, "/", None));
        assert_eq!(looked("/, 390"), work(None, "/", Some(390)));
        assert_eq!(looked("css/app.css"), work(None, "/css/app.css", None));
        assert_eq!(looked("http://127.0.0.1:8001/a?b=1, 1024px"), work(Some(8001), "/a?b=1", Some(1024)));
        assert_eq!(looked(":8001"), work(Some(8001), "/", None));
        assert!(looked("/, wide").is_err());
    }
}
