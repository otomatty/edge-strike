use worker::*;

#[event(fetch)]
async fn fetch(req: Request, _env: Env, _ctx: Context) -> Result<Response> {
    match req.path().as_str() {
        "/health" => Response::ok("ok"),
        _ => Response::error("Not Found", 404),
    }
}

#[durable_object(fetch)]
pub struct MatchRoom {}

impl DurableObject for MatchRoom {
    fn new(_state: State, _env: Env) -> Self {
        Self {}
    }

    async fn fetch(&self, _req: Request) -> Result<Response> {
        Response::ok("match room")
    }
}
