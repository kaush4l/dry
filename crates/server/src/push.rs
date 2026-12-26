//! The routes by which a paired device asks for notices while its page is
//! closed (`dry_core::remote`, `push.rs`, has the messages). The server keeps
//! and sends nothing itself: it asks the app (`Owner`).

use crate::guard;
use crate::routes::{Nothing, answer, problem_response, read_json};
use crate::shared::Shared;
use actix_web::web::{self, Data, Payload};
use actix_web::{HttpRequest, HttpResponse};
use dry_core::remote::{Done, PushKey, PushTo};

pub fn table(config: &mut web::ServiceConfig) {
    config
        .route("/v1/push", web::get().to(get_key))
        .route("/v1/push", web::post().to(post_to))
        .route("/v1/push/off", web::post().to(post_off));
}

async fn get_key(request: HttpRequest, shared: Data<Shared>) -> HttpResponse {
    answer(guard::device(&request, shared.devices.as_ref()).and_then(|_| shared.owner.push_key()).map(|key| PushKey { key }))
}

async fn post_to(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    let device = match guard::device(&request, shared.devices.as_ref()) {
        Ok(device) => device,
        Err(problem) => return problem_response(problem),
    };
    match read_json::<PushTo>(&request, body).await {
        Ok(to) => answer(shared.owner.push_to(&device.id, Some(to)).map(|()| Done { done: "notices are sent to this device".into() })),
        Err(problem) => problem_response(problem),
    }
}

async fn post_off(request: HttpRequest, shared: Data<Shared>, body: Payload) -> HttpResponse {
    let device = match guard::device(&request, shared.devices.as_ref()) {
        Ok(device) => device,
        Err(problem) => return problem_response(problem),
    };
    match read_json::<Nothing>(&request, body).await {
        Ok(_) => answer(shared.owner.push_to(&device.id, None).map(|()| Done { done: "no notices are sent to this device".into() })),
        Err(problem) => problem_response(problem),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::{Device, Devices, MemoryDevices};
    use crate::pairing::hash;
    use crate::shared::Owner;
    use actix_web::App;
    use actix_web::rt;
    use actix_web::test::{TestRequest, call_service, init_service};
    use dry_core::instances::fixture;
    use dry_core::remote::Problem;
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct Told(Mutex<Vec<(String, Option<String>)>>);

    impl Owner for Told {
        fn may_start(&self) -> bool {
            false
        }
        fn code_changed(&self) {}
        fn push_key(&self) -> Result<String, Problem> {
            Ok("the-key".into())
        }
        fn push_to(&self, device: &str, to: Option<PushTo>) -> Result<(), Problem> {
            self.0.lock().unwrap().push((device.to_string(), to.map(|to| to.endpoint)));
            Ok(())
        }
    }

    #[test]
    fn a_paired_device_and_nobody_else_says_where_its_notices_go() {
        let devices = Arc::new(MemoryDevices::new());
        devices.add(Device { id: "d1".into(), name: "phone".into(), hash: hash("secret"), paired: 1, seen: 1, remote: false, grant: None }).unwrap();
        let told = Arc::new(Told::default());
        let shared = Data::new(Shared::new("Studio Mac", Arc::new(fixture::Still::new(Vec::new())), devices, told.clone()));
        rt::System::new().block_on(async {
            let app = init_service(App::new().app_data(shared).configure(table)).await;
            let to = || TestRequest::post().uri("/v1/push").set_json(json!({ "endpoint": "https://web.push.apple.com/a", "p256dh": "k", "auth": "s" }));
            assert_eq!(call_service(&app, to().to_request()).await.status(), 401);
            assert_eq!(call_service(&app, TestRequest::get().uri("/v1/push").to_request()).await.status(), 401);
            let mine = ("authorization", "Bearer secret");
            assert_eq!(call_service(&app, TestRequest::get().uri("/v1/push").insert_header(mine).to_request()).await.status(), 200);
            assert_eq!(call_service(&app, to().insert_header(mine).to_request()).await.status(), 200);
            assert_eq!(call_service(&app, TestRequest::post().uri("/v1/push/off").insert_header(mine).set_json(json!({})).to_request()).await.status(), 200);
        });
        assert_eq!(*told.0.lock().unwrap(), [("d1".to_string(), Some("https://web.push.apple.com/a".to_string())), ("d1".to_string(), None)]);
    }
}
