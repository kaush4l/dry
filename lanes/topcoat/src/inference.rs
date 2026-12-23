//! Inference: asking the model. Blocking on purpose (plain, steppable code);
//! the engine runs it on a blocking thread so the server is never held up.

/// One message of a prompt: `system`, `user` or `assistant`, and what it says.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub role: &'static str,
    pub content: String,
}

/// Asks a model, and gives back its words.
pub trait Inference: Send + Sync {
    fn ask(&self, messages: &[Message]) -> Result<String, String>;
}

/// An OpenAI-style chat completions endpoint.
pub struct ChatInference {
    pub address: String,
    pub model: String,
    pub max_tokens: u32,
}

impl ChatInference {
    /// The model on this machine, unless DRY_MODEL_ADDRESS and DRY_MODEL say another (as engine-rs).
    pub fn from_env() -> ChatInference {
        ChatInference {
            address: std::env::var("DRY_MODEL_ADDRESS").unwrap_or("http://127.0.0.1:8873/v1".into()),
            model: std::env::var("DRY_MODEL").unwrap_or("Qwen4-35B-A3B-Deckard-CP2-q4q8-mtp".into()),
            max_tokens: 4096,
        }
    }
}

impl Inference for ChatInference {
    fn ask(&self, messages: &[Message]) -> Result<String, String> {
        let messages: Vec<serde_json::Value> =
            messages.iter().map(|m| serde_json::json!({ "role": m.role, "content": m.content })).collect();
        let body = serde_json::json!({ "model": self.model, "max_tokens": self.max_tokens, "messages": messages });
        let reply = ureq::post(format!("{}/chat/completions", self.address))
            .header("content-type", "application/json")
            .send(body.to_string())
            .map_err(|e| format!("asking {}: {e}", self.address))?
            .body_mut()
            .read_to_string()
            .map_err(|e| format!("reading the answer: {e}"))?;
        let reply: serde_json::Value = serde_json::from_str(&reply).map_err(|e| format!("{e}: {reply}"))?;
        reply["choices"][0]["message"]["content"].as_str().map(str::to_string).ok_or(format!("no words in: {reply}"))
    }
}

/// A model that plays fixed answers, one per ask, and keeps every prompt it was sent.
/// For the tests, and for trying the page without a model (DRY_MODEL=scripted).
pub struct Scripted {
    pub answers: std::sync::Mutex<std::collections::VecDeque<String>>,
    pub prompts: std::sync::Mutex<Vec<Vec<Message>>>,
    /// How long each answer takes, so a test can steer or stop while the model "thinks".
    pub delay: std::time::Duration,
}

impl Scripted {
    pub fn new(answers: &[&str], delay_ms: u64) -> Scripted {
        Scripted {
            answers: std::sync::Mutex::new(answers.iter().map(|a| a.to_string()).collect()),
            prompts: std::sync::Mutex::new(Vec::new()),
            delay: std::time::Duration::from_millis(delay_ms),
        }
    }

    /// Counts to `n`, one number per answer: what `engines/counter.md` asks for.
    pub fn counting(n: usize, delay_ms: u64) -> Scripted {
        let answers: Vec<String> = (1..=n)
            .map(|i| format!(r#"{{"say": "{i}", "done": "{}"}}"#, if i == n { "yes" } else { "no" }))
            .collect();
        Scripted::new(&answers.iter().map(String::as_str).collect::<Vec<_>>(), delay_ms)
    }
}

impl Inference for Scripted {
    fn ask(&self, messages: &[Message]) -> Result<String, String> {
        self.prompts.lock().unwrap().push(messages.to_vec());
        std::thread::sleep(self.delay);
        self.answers.lock().unwrap().pop_front().ok_or("the script has no more answers".into())
    }
}
