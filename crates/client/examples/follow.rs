//! Prints what a session says and does, as it comes: `cargo run -p saarthi-client --example follow -- s_4f0c…`
use saarthi_client::{Failure, connect, facts::Role};

#[tokio::main]
async fn main() -> Result<(), Failure> {
    let id = std::env::args().nth(1).expect("a session's id");
    let mut items = connect().await?.session(id).items().last(50).follow();
    while let Some(item) = items.next().await {
        let item = item?;
        match (item.role(), &item.tool) {
            (Role::User, _) => println!("> {}", item.text),
            (Role::Assistant, _) => println!("{}", item.text),
            // A call comes again with what it gave.
            (Role::Tool, Some(tool)) if tool.output.is_none() => println!("  {} {}", tool.name, tool.input),
            _ => {}
        }
    }
    Ok(())
}
