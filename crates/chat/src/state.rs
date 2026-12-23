//! state.rs: how a request ended, as one type. It is kept in the chat, the last message of every
//! request, so it is still known after the app was closed: a request with no such message was cut off,
//! or works still.

use engine::message::REPLIED;
use engine::{Error, Message, Role};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequestState {
    /// The person has the reply.
    Replied,
    /// The person stopped it.
    Stopped,
    /// The model's answers could not be read, and why.
    Unread(String),
    /// Anything else that ended it: the model could not be reached, say.
    Failed(String),
}

const STOPPED: &str = "stopped by the person";
const UNREAD: &str = "could not be read: ";
const FAILED: &str = "failed: ";

impl RequestState {
    pub fn of(reply: &Result<String, Error>) -> Self {
        match reply {
            Ok(_) => RequestState::Replied,
            Err(Error::ByPerson) => RequestState::Stopped,
            Err(Error::Unread(why)) => RequestState::Unread(why.clone()),
            Err(problem) => RequestState::Failed(problem.to_string()),
        }
    }

    /// How the last request of a chat ended; none when nothing was asked, or it has not ended.
    pub fn last(messages: &[Message]) -> Option<Self> {
        let last = messages.iter().rev().find(|message| matches!(message.role, Role::Person | Role::Ended))?;
        if last.role == Role::Ended { Some(Self::read(&last.words)) } else { None }
    }

    /// As the chat keeps it.
    pub(crate) fn words(&self) -> String {
        match self {
            RequestState::Replied => REPLIED.to_string(),
            RequestState::Stopped => STOPPED.to_string(),
            RequestState::Unread(why) => format!("{UNREAD}{why}"),
            RequestState::Failed(why) => format!("{FAILED}{why}"),
        }
    }

    fn read(words: &str) -> Self {
        match words {
            REPLIED => RequestState::Replied,
            STOPPED => RequestState::Stopped,
            _ => match words.strip_prefix(UNREAD) {
                Some(why) => RequestState::Unread(why.to_string()),
                None => RequestState::Failed(words.strip_prefix(FAILED).unwrap_or(words).to_string()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_a_request_ended_is_read_back_as_it_was_kept() {
        for reply in [Ok("Hi.".to_string()), Err(Error::ByPerson), Err(Error::Unread("no act []".into())), Err(Error::Model("refused\ntwice".into()))] {
            let state = RequestState::of(&reply);
            let kept = [Message::now(Role::Person, "hi"), Message::now(Role::Ended, state.words())];
            assert_eq!(RequestState::last(&kept), Some(state));
        }
        assert_eq!(RequestState::last(&[Message::now(Role::Ended, REPLIED), Message::now(Role::Person, "and?")]), None);
    }
}
