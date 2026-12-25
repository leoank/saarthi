use saarthi_proto::control::v2::{HelloRequest, HelloResponse, REVISION, You, hub_server};
use tonic::{Request, Response, Status};

use crate::node_service::Hub;

/// The oldest clients it serves.
const OLDEST: u32 = 1;

#[tonic::async_trait]
impl hub_server::Hub for Hub {
    async fn hello(&self, request: Request<HelloRequest>) -> Result<Response<HelloResponse>, Status> {
        let client = self.client(&request)?;
        let tailnet = request.extensions().get::<saarthi_tailnet::Remote>().map(|r| r.tailnet_name().to_string());
        let r = request.into_inner();
        tracing::info!(%client, program = %r.client, revision = r.revision, "a client connected");
        Ok(Response::new(HelloResponse {
            version: env!("CARGO_PKG_VERSION").into(),
            revision: REVISION,
            oldest: OLDEST,
            hub_away: false,
            you: Some(You {
                person: self.person(&client),
                launcher: format!("client:{client}"),
                node: String::new(),
                tailnet: tailnet.unwrap_or_default(),
            }),
        }))
    }
}
