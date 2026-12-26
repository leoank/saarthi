use saarthi_proto::control::v2::{
    HelloRequest, HelloResponse, InvitedRequest, InvitedResponse, REVISION, RedeemRequest, RedeemResponse, You,
    hub_server,
};
use tonic::{Request, Response, Status};

use crate::activity::From;
use crate::node_service::Hub;
use crate::who::Who;

/// The oldest clients it serves.
const OLDEST: u32 = 1;

#[tonic::async_trait]
impl hub_server::Hub for Hub {
    async fn hello(&self, request: Request<HelloRequest>) -> Result<Response<HelloResponse>, Status> {
        let client = self.client(&request)?;
        let tailnet = request.extensions().get::<saarthi_tailnet::Remote>().map(|r| r.tailnet_name().to_string());
        let r = request.into_inner();
        tracing::info!(%client, program = %r.client, revision = r.revision, "a client connected");
        let node = if let Who::Session { node, .. } = &client { node.clone() } else { String::new() };
        Ok(Response::new(HelloResponse {
            version: env!("CARGO_PKG_VERSION").into(),
            revision: REVISION,
            oldest: OLDEST,
            hub_away: false,
            hub_refuses: false,
            hub_said: String::new(),
            you: Some(You {
                person: client.person().into(),
                launcher: client.launcher(),
                node,
                tailnet: tailnet.unwrap_or_default(),
            }),
        }))
    }

    async fn invited(&self, request: Request<InvitedRequest>) -> Result<Response<InvitedResponse>, Status> {
        let from = self.whence(&request).await;
        self.look_at_invite(&request.into_inner().code, &from).await.map(Response::new)
    }

    async fn redeem(&self, request: Request<RedeemRequest>) -> Result<Response<RedeemResponse>, Status> {
        let from = self.whence(&request).await;
        Hub::redeem(self, request.into_inner(), &from).await.map(Response::new)
    }
}

impl Hub {
    /// Where somebody is of whom nothing else is known.
    async fn whence<T>(&self, request: &Request<T>) -> String {
        match request.extensions().get::<From>() {
            Some(from) => self.activity.address(from).await,
            None => String::new(),
        }
    }
}
