//! The missions' routes: what a paired device sees of the missions that work on this machine, and says to one.
//! All that they show is in the missions' records, so it is the same whichever device asks, and after a restart.
//!
//! | method, path                                     | sends          | 200 answer | may |
//! |--------------------------------------------------|----------------|------------|-----|
//! | `GET  /v1/missions`                              | –              | `{"missions":[…]}`, each whole | see |
//! | `GET  /v1/missions/{name}`                       | –              | that one   | see |
//! | `GET  /v1/missions/{name}/agents/{agent}/log?from=` | –           | `{"from":n,"said":[…]}`: what was said in its chat, from the `from`th on | see |
//! | `GET  /v1/mission-page?quest=&item=&page=&step=&file=&all=&language=` | – | what the app's own page shows with that open: who works, a log, the files that changed and the lines of one | see |
//! | `GET  /v1/own-tools?language=`                   | –              | what the person's own tools that stand on the dashboard say | see |
//! | `POST /v1/missions/{name}/stop`                  | `{}`           | `Done`     | steer |
//! | `POST /v1/missions/{name}/say`                   | `Said`         | `Done`     | work as you |
//! | `POST /v1/missions/{name}/answer`                | `Answered`     | `Done`     | work as you |
//! | `POST /v1/missions/{name}/go-on`                 | `{}`           | `Done`     | work as you |
//!
//! A mission writes and runs commands in its folder without asking, with your sign-in. So whoever says something
//! to one has work done as you: that is the remote control's alone (`grants.rs`). To stop one, a device needs less.
//! No device begins a mission or gives it more than it has: there is no route for it (`/v1/call`, on this machine).
//!
//! What changes is told in `/v1/events`: `mission`, that one whole, and `mission_gone`.

use std::collections::BTreeMap;

use actix_web::web::{self, Data, Path, Payload, Query};
use actix_web::{HttpRequest, HttpResponse};
use dry_core::remote::{Code, Done, Problem};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::grants::Wants;
use crate::guard::{self, Caller};
use crate::routes::{Nothing, answer, problem_response, read_json};
use crate::sessions::{host_looked, may_see};
use crate::shared::Shared;

pub fn table(config: &mut web::ServiceConfig) {
    config
        .route("/v1/missions", web::get().to(get_missions))
        .route("/v1/mission-page", web::get().to(get_page))
        .route("/v1/own-tools", web::get().to(get_own_tools))
        .route("/v1/missions/{name}", web::get().to(get_mission))
        .route("/v1/missions/{name}/agents/{agent}/log", web::get().to(get_log))
        .route("/v1/missions/{name}/say", web::post().to(post_say))
        .route("/v1/missions/{name}/answer", web::post().to(post_answer))
        .route("/v1/missions/{name}/stop", web::post().to(post_stop))
        .route("/v1/missions/{name}/go-on", web::post().to(post_go_on));
}

/// What is said to a mission: to its super agent, or to the one that is named.
#[derive(Deserialize)]
struct Said {
    words: String,
    #[serde(default)]
    agent: String,
}

/// The answer to a question of a mission, by its number from 1.
#[derive(Deserialize)]
struct Answered {
    question: usize,
    answer: String,
}

#[derive(Deserialize)]
struct From {
    #[serde(default)]
    from: usize,
}

/// The name a mission goes by, as it is in what the app gives of it.
pub fn name_of(mission: &Value) -> &str {
    mission["name"].as_str().unwrap_or_default()
}

/// The mission of this name. A name from a request is only looked for among those there are.
fn known(shared: &Shared, name: &str) -> Result<Value, Problem> {
    shared.sessions.missions().into_iter().find(|mission| name_of(mission) == name).ok_or_else(|| Problem::new(Code::NotFound, "No mission has that name."))
}

/// Whoever may see the sessions sees the missions. One that may not is told what it asked for, and where it is allowed.
fn sees(request: &HttpRequest, shared: &Shared) -> Result<(), Problem> {
    may_see(request, shared).map(|_| ()).map_err(|problem| match problem.code {
        Code::SeeingOff => Problem::new(Code::SeeingOff, "This device is not let see what is worked on there. Seeing sessions from another device is switched off on that computer: its owner switches it on there, on the page Server."),
        _ => problem,
    })
}

async fn get_missions(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    answer(sees(&request, &shared).map(|_| json!({ "missions": shared.sessions.missions() })))
}

async fn get_mission(request: HttpRequest, shared: Data<Shared>, name: Path<String>) -> HttpResponse {
    answer(sees(&request, &shared).and_then(|_| known(&shared, &name)))
}

async fn get_page(request: HttpRequest, shared: Data<Shared>, asked: Query<BTreeMap<String, String>>) -> HttpResponse {
    let may = sees(&request, &shared).and_then(|_| asked.get("quest").filter(|name| !name.is_empty()).map_or(Ok(()), |name| known(&shared, name).map(|_| ())));
    answer(may.and_then(|()| shared.sessions.mission_page(&asked)))
}

async fn get_own_tools(request: HttpRequest, shared: Data<Shared>, asked: Query<BTreeMap<String, String>>) -> HttpResponse {
    let language = asked.get("language").map(String::as_str).unwrap_or_default();
    answer(sees(&request, &shared).map(|_| shared.sessions.own_tools(language)))
}

async fn get_log(request: HttpRequest, shared: Data<Shared>, path: Path<(String, String)>, from: Query<From>) -> HttpResponse {
    let (name, agent) = path.into_inner();
    let said = sees(&request, &shared).and_then(|_| known(&shared, &name)).and_then(|_| shared.sessions.mission_log(&name, &agent));
    answer(said.map(|said| json!({ "from": from.from, "said": said.into_iter().skip(from.from).collect::<Vec<_>>() })))
}

async fn post_say(request: HttpRequest, shared: Data<Shared>, name: Path<String>, body: Payload) -> HttpResponse {
    act(request, shared, name, body, Wants::WorkAsYou, "say_to_mission", |said: Said| json!({ "words": said.words, "agent": said.agent })).await
}

async fn post_answer(request: HttpRequest, shared: Data<Shared>, name: Path<String>, body: Payload) -> HttpResponse {
    act(request, shared, name, body, Wants::WorkAsYou, "answer_mission", |said: Answered| json!({ "question": said.question.to_string(), "answer": said.answer })).await
}

async fn post_stop(request: HttpRequest, shared: Data<Shared>, name: Path<String>, body: Payload) -> HttpResponse {
    act(request, shared, name, body, Wants::SteerInstances, "stop_mission", |_: Nothing| json!({})).await
}

async fn post_go_on(request: HttpRequest, shared: Data<Shared>, name: Path<String>, body: Payload) -> HttpResponse {
    // (Whether it may fetch packages, or go beyond the plan, stays as it was: that is given on this machine.)
    act(request, shared, name, body, Wants::WorkAsYou, "go_on_with_mission", |_: Nothing| json!({})).await
}

/// One of the app's tools, on one mission, for whoever may: refused before the body is read.
async fn act<T: DeserializeOwned>(request: HttpRequest, shared: Data<Shared>, name: Path<String>, body: Payload, wants: Wants, tool: &str, given: impl FnOnce(T) -> Value) -> HttpResponse {
    let may = guard::caller(&request, &shared).and_then(|caller| match caller {
        Caller::Local => Ok(()),
        Caller::Device(device) => shared.asks(&device, wants),
    });
    if let Err(refused) = may.and_then(|()| known(&shared, &name)) {
        return problem_response(refused);
    }
    let mut arguments = match read_json::<T>(&request, body).await {
        Ok(asked) => given(asked),
        Err(problem) => return problem_response(problem),
    };
    arguments["mission"] = json!(*name);
    let called = shared.sessions.call(tool, arguments);
    host_looked(&shared).await;
    answer(called.map(|done| Done { done }).map_err(|why| Problem::new(Code::Refused, why)))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use actix_web::test::{TestRequest, call_service, init_service, read_body_json};
    use actix_web::{App, rt};
    use dry_core::instances::fixture::Still;
    use dry_core::remote::{Grant, May};

    use super::*;
    use crate::Devices;
    use crate::devices::{Device, MemoryDevices};
    use crate::pairing::hash;
    use crate::sessions::fixture::Scripted;

    fn shared(sees: bool) -> (Data<Shared>, Arc<Scripted>) {
        let devices = Arc::new(MemoryDevices::new());
        for (n, grant) in [None, Some(Grant::Watch), Some(Grant::Control)].into_iter().enumerate() {
            let id = format!("d{n}");
            devices.add(Device { hash: hash(&id), id, name: "phone".into(), paired: 1, seen: 1, remote: grant.is_some(), grant }).unwrap();
        }
        let scripted = Arc::new(Scripted::allowing(May { see_sessions: sees, type_into_sessions: true, open_sessions: true }));
        scripted.state.lock().unwrap().missions = vec![json!({ "name": "shop", "stands": "at work" })];
        let shared = Shared::new("Studio Mac", Arc::new(Still::new(vec![])), devices, Arc::new(crate::Fixed { may_start: true })).with_sessions(Arc::new(Arc::clone(&scripted)));
        (Data::new(shared), scripted)
    }

    /// The status each of the three devices gets, and one with no token: no grant, watch, control, nobody.
    fn asked(sees: bool, method: &str, path: &str, body: Value) -> ([u16; 4], Vec<String>, Value) {
        let (shared, scripted) = shared(sees);
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(crate::routes::table)).await;
            let (mut statuses, mut last) = ([0; 4], Value::Null);
            for (n, token) in ["d0", "d1", "d3", "d2"].into_iter().enumerate() {
                let request = if method == "get" { TestRequest::get() } else { TestRequest::post().set_json(&body) };
                let came = call_service(&app, request.uri(path).insert_header(("authorization", format!("Bearer {token}"))).to_request()).await;
                statuses[n] = came.status().as_u16();
                last = read_body_json(came).await;
            }
            // (Asked last, the remote control's answer is the one that is kept.)
            statuses.swap(2, 3);
            (statuses, scripted.asked(), last)
        })
    }

    #[test]
    fn a_device_sees_the_missions_as_it_sees_the_sessions() {
        assert_eq!(asked(true, "get", "/v1/missions", Value::Null).0, [200, 200, 200, 401]);
        assert_eq!(asked(false, "get", "/v1/missions", Value::Null).0, [403, 200, 200, 401], "no grant, and the switch is off");
        assert_eq!(asked(true, "get", "/v1/missions/shop", Value::Null).2["stands"], "at work");
        assert_eq!(asked(true, "get", "/v1/missions/other", Value::Null).0, [404, 404, 404, 401]);
        let log = asked(true, "get", "/v1/missions/shop/agents/page/log?from=1", Value::Null).2;
        assert_eq!(log, json!({ "from": 1, "said": [{ "words": "second" }] }));
    }

    /// What it shows of a mission is no more than the sessions show, and only of one there is.
    #[test]
    fn a_device_sees_the_page_of_a_mission_as_it_sees_the_sessions() {
        assert_eq!(asked(true, "get", "/v1/mission-page", Value::Null).0, [200, 200, 200, 401]);
        assert_eq!(asked(false, "get", "/v1/mission-page?quest=shop", Value::Null).0, [403, 200, 200, 401], "no grant, and the switch is off");
        assert_eq!(asked(true, "get", "/v1/mission-page?quest=../shop", Value::Null).0, [404, 404, 404, 401]);
        assert_eq!(asked(true, "get", "/v1/mission-page?quest=shop&file=docs%2Fa%20b.md", Value::Null).2, json!({ "asked": { "quest": "shop", "file": "docs/a b.md" } }));
    }

    #[test]
    fn a_device_sees_what_the_persons_own_tools_say_and_nobody_else_does() {
        assert_eq!(asked(true, "get", "/v1/own-tools?language=es", Value::Null).0, [200, 200, 200, 401]);
        assert_eq!(asked(false, "get", "/v1/own-tools", Value::Null).0, [403, 200, 200, 401], "no grant, and the switch is off");
        assert_eq!(asked(true, "get", "/v1/own-tools?language=es", Value::Null).2, json!([{ "id": "bins", "says": "es" }]));
        assert_eq!(asked(true, "post", "/v1/own-tools", json!({})).0, [404, 404, 404, 404], "and there is no way to have one run");
    }

    #[test]
    fn only_the_remote_control_has_a_mission_do_something_and_a_watching_one_does_not_even_stop_it() {
        let (say, answers) = (json!({ "words": "blue" }), json!({ "question": 1, "answer": "yes" }));
        let (status, called, _) = asked(true, "post", "/v1/missions/shop/say", say.clone());
        assert_eq!((status, called), ([403, 403, 200, 401], vec![r#"call say_to_mission {"words":"blue","agent":"","mission":"shop"}"#.to_string()]));
        let (status, called, _) = asked(true, "post", "/v1/missions/shop/answer", answers);
        assert_eq!((status, called), ([403, 403, 200, 401], vec![r#"call answer_mission {"question":"1","answer":"yes","mission":"shop"}"#.to_string()]));
        // What it is not to have asked for is not passed on.
        let (status, called, _) = asked(true, "post", "/v1/missions/shop/go-on", json!({ "fetch": "on", "beyond": "on" }));
        assert_eq!((status, called), ([403, 403, 200, 401], vec![r#"call go_on_with_mission {"mission":"shop"}"#.to_string()]));
        let (status, called, _) = asked(true, "post", "/v1/missions/shop/stop", json!({}));
        assert_eq!((status, called.len()), ([200, 403, 200, 401], 2));
        // "every" is a word of the tool's, and no mission.
        assert_eq!(asked(true, "post", "/v1/missions/every/stop", json!({})).1, Vec::<String>::new());
    }
}
