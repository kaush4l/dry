//! What dry-agent was started with, read from the command line by hand.

use dry_core::engine::wire::WIRES;
use std::path::{Path, PathBuf};

/// Where an endpoint file is looked for when the engine names its model
/// and `--model` is not given: `state/models/<name>.md`, from the folder
/// the program is started in.
pub const MODELS: &str = "state/models";

/// The helper engine's file, carried inside this program, so it runs from
/// any folder without `--engine`.
// (`include_str!`: the file's text is put into the program when it is
// compiled, as a constant string.)
pub const HELPER: &str = include_str!("../../../engines/helper.md");

/// How to start dry-agent, shown when the arguments are wrong. The list of
/// APIs comes from `WIRES`, so a new API shows here without an edit.
pub fn usage() -> String {
    let names: Vec<&str> = WIRES.iter().map(|wire| wire.name()).collect();
    format!(
        "\
Usage: dry-agent [--model <endpoint.md>] [options]

  --model <file.md>    the model's endpoint file (default: {MODELS}/<name>.md,
                       when the engine's `## model` names one)
  --engine <file.md>   the engine's file (default: the helper engine,
                       carried inside this program)
  --api <name>         speak another API to the same server: {}
  --folder <dir>       the folder the engine works in (default: here)
  --run <file.json>    where the run is kept; carried on if it is there
                       (default: <folder>/.dry/run.json)
  --sealed <file.wasm> run the engine inside this sealed instance file
                       (default: the engine built into this program)
  --yes                allow every call without asking
  --say <words>        say this, run until the reply, and stop.
                       Without it, each line typed is said in turn.",
        names.join(", ")
    )
}

/// Everything the program was started with, defaults filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct Arguments {
    /// The engine's file given with `--engine`. `None`: the helper engine
    /// carried inside this program (`HELPER`).
    pub engine: Option<PathBuf>,
    /// The endpoint file given with `--model`. `None`: the one the engine
    /// names (see `model_file`).
    pub model: Option<PathBuf>,
    pub api: Option<String>,
    pub folder: PathBuf,
    pub run: PathBuf,
    /// The sealed instance file the engine runs in. `None`: the engine
    /// built into this program.
    pub sealed: Option<PathBuf>,
    pub yes: bool,
    pub say: Option<String>,
}

/// The arguments, from the words after the program's name; or what is
/// wrong, with the usage.
pub fn read(given: &[String]) -> Result<Arguments, String> {
    let mut engine = None;
    let mut model = None;
    let mut api = None;
    let mut folder = PathBuf::from(".");
    let mut run = None;
    let mut sealed = None;
    let mut yes = false;
    let mut say = None;

    let mut words = given.iter();
    // (`while let`: take the next word until there are none.)
    while let Some(word) = words.next() {
        match word.as_str() {
            "--engine" => engine = Some(PathBuf::from(value(&mut words, word)?)),
            "--model" => model = Some(PathBuf::from(value(&mut words, word)?)),
            "--api" => api = Some(value(&mut words, word)?),
            "--folder" => folder = PathBuf::from(value(&mut words, word)?),
            "--run" => run = Some(PathBuf::from(value(&mut words, word)?)),
            "--sealed" => sealed = Some(PathBuf::from(value(&mut words, word)?)),
            "--say" => say = Some(value(&mut words, word)?),
            "--yes" => yes = true,
            "--help" | "-h" => return Err(usage()),
            other => return Err(format!("`{other}` is not something dry-agent takes.\n\n{}", usage())),
        }
    }
    let run = run.unwrap_or_else(|| folder.join(".dry").join("run.json"));
    Ok(Arguments { engine, model, api, folder, run, sealed, yes, say })
}

/// The word after an option that needs one. A word starting with `--` is
/// taken as a forgotten value (`--model --yes`), except after `--say`, whose
/// words may start with anything.
// (`std::slice::Iter<String>`: a cursor over the words, as Java's `Iterator<String>`.)
fn value(words: &mut std::slice::Iter<String>, option: &str) -> Result<String, String> {
    match words.next() {
        Some(word) if option == "--say" || !word.starts_with("--") => Ok(word.clone()),
        _ => Err(format!("{option} needs a value after it.\n\n{}", usage())),
    }
}

/// The endpoint file to use: the one given with `--model`; else the one
/// the engine names under `## model`, as `state/models/<name>.md`; else
/// a sentence asking for one.
pub fn model_file(given: Option<&Path>, named_by_engine: Option<&str>) -> Result<PathBuf, String> {
    if let Some(file) = given {
        return Ok(file.to_path_buf());
    }
    match named_by_engine {
        Some(name) => Ok(Path::new(MODELS).join(format!("{name}.md"))),
        None => Err(format!("Give the model's endpoint file with --model, or name a model under `## model` in the engine's file.\n\n{}", usage())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn nothing_is_required_and_the_rest_has_defaults() {
        let arguments = read(&words("")).unwrap();
        assert_eq!(arguments.model, None);
        assert_eq!(arguments.engine, None, "the helper engine carried inside");
        assert_eq!(arguments.folder, PathBuf::from("."));
        assert_eq!(arguments.run, PathBuf::from("./.dry/run.json"));
        assert_eq!((arguments.api, arguments.sealed, arguments.yes, arguments.say), (None, None, false, None));
    }

    #[test]
    fn every_option_is_read() {
        let given = words("--engine e.md --model m.md --api messages --folder work --run r.json --sealed i.wasm --yes --say hello");
        let arguments = read(&given).unwrap();
        assert_eq!(arguments, Arguments {
            engine: Some("e.md".into()),
            model: Some("m.md".into()),
            api: Some("messages".into()),
            folder: "work".into(),
            run: "r.json".into(),
            sealed: Some("i.wasm".into()),
            yes: true,
            say: Some("hello".into()),
        });
    }

    #[test]
    fn the_run_file_is_kept_in_the_folder_given() {
        assert_eq!(read(&words("--model m.md --folder work")).unwrap().run, PathBuf::from("work/.dry/run.json"));
    }

    #[test]
    fn what_is_wrong_is_said_with_the_usage() {
        assert!(read(&words("--model")).unwrap_err().starts_with("--model needs a value after it."));
        assert!(read(&words("--model m.md --fly")).unwrap_err().starts_with("`--fly` is not something dry-agent takes."));
        assert!(read(&words("--engine --yes --model m.md")).unwrap_err().contains("Usage:"));
    }

    #[test]
    fn the_model_file_is_the_one_given_else_the_one_the_engine_names() {
        assert_eq!(model_file(Some(Path::new("m.md")), Some("local")), Ok(PathBuf::from("m.md")));
        assert_eq!(model_file(None, Some("local")), Ok(PathBuf::from("state/models/local.md")));
        let problem = model_file(None, None).unwrap_err();
        assert!(problem.starts_with("Give the model's endpoint file with --model, or name a model"), "{problem}");
    }

    #[test]
    fn the_usage_names_every_api_the_app_speaks() {
        for wire in WIRES {
            assert!(usage().contains(wire.name()), "{}", wire.name());
        }
    }

    #[test]
    fn the_words_after_say_may_start_with_two_dashes() {
        let given = vec!["--model".to_string(), "m.md".to_string(), "--say".to_string(), "--verbose: what does it do?".to_string()];
        assert_eq!(read(&given).unwrap().say.as_deref(), Some("--verbose: what does it do?"));
    }
}
