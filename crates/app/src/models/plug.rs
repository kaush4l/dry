//! A plug: a program of the person's own that listens or speaks (`crates/plug`, docs/plugs.md), as a worker of a
//! model's thread. What it can be set to is in its file, and goes to it by the file's keys: nothing here knows one.

use dry_core::engine::split;
use dry_core::models::{Kind, Model, Role};
use dry_core::voice::sound::Resampler;
use dry_core::voice::{HearLive, Live, Say, Sound, Speak, Why, Worker};
use dry_plug::{Options, Problem, Program, Words};
use serde_json::Value;

/// Start it, and wait until its model is loaded.
pub fn start(model: &Model) -> Result<Worker, Why> {
    let mut plug = Plug { model: model.clone(), program: None, is_heard: false, resampler: None };
    plug.program().map_err(|problem| Why::Failed(problem.why().to_string()))?;
    Ok(if model.roles.contains(&Role::Listen) { Worker::HearsLive(Box::new(plug)) } else { Worker::Speaks(Box::new(plug)) })
}

struct Plug {
    model: Model,
    /// None: it is gone, and is started again when it is asked next.
    program: Option<Program>,
    /// It was told that someone speaks, and not that this ended.
    is_heard: bool,
    /// Makes the microphone's sound as many samples a second as the program takes.
    resampler: Option<Resampler>,
}

impl Plug {
    fn program(&mut self) -> Result<&mut Program, Problem> {
        let program = match self.program.take() {
            Some(program) => program,
            None => Program::start(&split(&self.model.program))?,
        };
        Ok(self.program.insert(program))
    }

    /// Ask it. One that is gone is let go of, so that the next time it is another.
    fn ask<T>(&mut self, what: impl FnOnce(&mut Program) -> Result<T, Problem>) -> Result<T, Why> {
        self.program().and_then(what).map_err(|problem| {
            if let Problem::Gone(_) = problem {
                (self.program, self.is_heard) = (None, false);
            }
            Why::Failed(format!("{}: {}", self.model.name, problem.why()))
        })
    }

    /// What is set of it, each as its kind says, and the language.
    fn options(&self, language: &str, set: &[(String, String)]) -> Options {
        let typed = |key: &str, value: &str| match self.model.parameters.iter().find(|one| one.key == key).map(|one| &one.kind) {
            Some(Kind::Number { .. }) => value.parse::<f64>().map_or_else(|_| value.into(), Value::from),
            Some(Kind::Switch) => Value::from(value == "on"),
            _ => value.into(),
        };
        let own = set.iter().filter(|(_, value)| !value.is_empty()).map(|(key, value)| (key.clone(), typed(key, value)));
        std::iter::once(("language".to_string(), Value::from(language))).chain(own).collect()
    }
}

fn live(words: Vec<Words>) -> Vec<Live> {
    words.into_iter().map(|Words { words, is_final }| Live::Words { words, is_final }).collect()
}

impl HearLive for Plug {
    fn begin(&mut self, language: &str, options: &[(String, String)]) -> Result<(), Why> {
        if self.is_heard {
            self.end()?;
        }
        let options = self.options(language, options);
        self.resampler = None;
        self.ask(|program| program.begin(&options))?;
        self.is_heard = true;
        Ok(())
    }

    fn more(&mut self, sound: &Sound) -> Result<Vec<Live>, Why> {
        let rate = self.program.as_ref().map_or(sound.rate, Program::rate);
        let resampler = self.resampler.get_or_insert_with(|| Resampler::new(sound.rate, rate));
        let samples = resampler.more(&sound.samples);
        self.ask(|program| program.sound(&samples)).map(live)
    }

    fn end(&mut self) -> Result<Vec<Live>, Why> {
        self.is_heard = false;
        let last = self.resampler.take().map(Resampler::end).unwrap_or_default();
        let came = self.ask(|program| {
            let mut came = program.sound(&last)?;
            came.extend(program.end()?);
            Ok(came)
        })?;
        Ok(live(came))
    }
}

impl Speak for Plug {
    fn say(&mut self, what: &Say, give: &mut dyn FnMut(Sound) -> bool) -> Result<(), Why> {
        let options = self.options(&what.language, &what.options);
        self.ask(|program| {
            let rate = program.rate();
            program.say(&what.words, &options, &mut |samples| give(Sound { samples, rate }))
        })
    }
}
