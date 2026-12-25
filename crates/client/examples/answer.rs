//! Allows what the sessions that this app launched want to read, and leaves the rest to a person:
//! `cargo run -p saarthi-client --example answer`
use saarthi_client::{Change, Failure, connect, facts::ToolKind, mine};

#[tokio::main]
async fn main() -> Result<(), Failure> {
    let hub = connect().await?;
    let mut watch = hub.watch(mine());
    while let Some(change) = watch.next().await {
        let Change::Request(request) = change? else { continue };
        let Some(tool) = request.tool.filter(|_| request.can_resolve) else { continue };
        if tool.kind() == ToolKind::Read {
            match hub.allow(&request.id).await {
                Ok(()) => println!("allowed: {} {}", tool.name, tool.input),
                Err(Failure::Closed { closed, .. }) => println!("{} was there first", closed.by),
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}
