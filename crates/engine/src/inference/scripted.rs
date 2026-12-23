//! inference/scripted.rs: stands in for a model, giving back fixed answers in order. For tests and
//! demos. Its tokenizer stands in too: one token a word.

use std::collections::VecDeque;
use std::sync::Mutex;

use crate::Error;
use crate::inference::{Asked, Inference, Picture};

pub struct Scripted {
    pub answers: Mutex<VecDeque<String>>,
    /// The picture each question came with, in order.
    pub saw: Mutex<Vec<Option<Picture>>>,
    /// The most tokens it is said to take.
    pub window: Option<usize>,
}

impl Scripted {
    pub fn new<S: Into<String>>(answers: impl IntoIterator<Item = S>) -> Self {
        Scripted { answers: Mutex::new(answers.into_iter().map(Into::into).collect()), saw: Mutex::default(), window: None }
    }
}

impl Inference for Scripted {
    fn ask<'a>(&'a self, _prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        self.saw.lock().unwrap().push(picture.cloned());
        let next = self.answers.lock().unwrap().pop_front();
        Box::pin(async move { next.ok_or_else(|| Error::Model("the script has no answers left".into())) })
    }

    fn count<'a>(&'a self, text: &'a str) -> Asked<'a, Option<usize>> {
        let words = text.split_whitespace().count();
        Box::pin(async move { Some(words) })
    }

    fn window(&self) -> Option<usize> {
        self.window
    }

    fn about(&self) -> Vec<(String, String)> {
        vec![("kind".into(), "scripted".into()), ("answers left".into(), self.answers.lock().unwrap().len().to_string())]
    }
}
