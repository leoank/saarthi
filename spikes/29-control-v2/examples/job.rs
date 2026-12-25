use control_v2::sdk::{self, On, mine};
use tokio_stream::StreamExt;

#[tokio::main]
async fn main() -> Result<(), tonic::Status> {
    let hub = sdk::connect().await?;
    let s = hub.start(On::node("ghost001").dir("/srv/x")).prompt("go").label("job", "42").await?;
    println!("{}", s.wait().await?.reply);

    let mut items = s.items();
    println!("{}", items.next().await.map(|i| i.text).unwrap_or_default());

    s.send("long work").await?;
    s.interrupt().await?;
    println!("{:?}", s.wait().await?.end);

    let mut watch = hub.watch(mine());
    s.send("ask first").await?;
    while watch.get(|seen| seen.requests.is_empty()) && watch.next().await {}
    for r in hub.requests().await? {
        r.allow().await?;
    }
    println!("{}", s.wait().await?.reply);
    Ok(())
}
