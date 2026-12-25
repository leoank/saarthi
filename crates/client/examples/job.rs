//! `SAARTHI_HUB=http://hub:7700 SAARTHI_TOKEN_FILE=~/token cargo run -p saarthi-client --example job -- ghost001 /srv/x`
use saarthi_client::{Failure, Hub, On, Waited, connect, facts::Reason};

#[tokio::main]
async fn main() -> Result<(), Failure> {
    let mut args = std::env::args().skip(1);
    let on = On::node(args.next().expect("a machine")).dir(args.next().expect("a directory"));
    job(connect().await?, on).await.map(|said| said.iter().for_each(|s| println!("{s}")))
}

pub async fn job(hub: Hub, on: On) -> Result<Vec<String>, Failure> {
    let mut s = hub.start(on).prompt("go").label("job", "42").account("work").await?;
    let mut said = vec![s.wait().await?.reply];

    s.send("long work").await?;
    s.interrupt().await?;
    assert_ne!(s.wait().await?.end, Reason::Done);

    s.send("ask first").await?;
    while let Waited::Asked(request) = s.wait_or_asked().await? {
        hub.allow(&request.id).await?;
    }
    s.send("and then").await?;
    said.push(s.wait().await?.reply);
    Ok(said)
}
