//! ask <hub, http://…> <file with a client's token> <where the numbers go> <node id> <session id>: what a person waits for, asked of
//! a hub over control v1, which hubs of 0.29 and of 0.30 serve alike. Five times each: the best and the worst, how many answers and
//! bytes. No word of an answer is printed; the statistics' figures go to a file, their names hashed, to be compared.
//! With `delete` for the file it deletes that session instead. Built in place of `crates/cli/src/main.rs` (ask.sh), which has all it needs.

use std::hash::{Hash, Hasher};
use std::io::Write;
use std::time::{Duration, Instant};

use saarthi_proto::control::v1::*;
use saarthi_proto::prost::Message;
use tonic::codec::{Codec, DecodeBuf, Decoder, EncodeBuf, Encoder};
use tonic::{Request, Status, transport::Channel};

/// Sends a message as it is and takes any as its bytes: events are of another package on either side.
#[derive(Default, Clone)]
struct Raw;
impl Codec for Raw {
    type Encode = Vec<u8>;
    type Decode = Vec<u8>;
    type Encoder = Raw;
    type Decoder = Raw;
    fn encoder(&mut self) -> Raw {
        Raw
    }
    fn decoder(&mut self) -> Raw {
        Raw
    }
}
impl Encoder for Raw {
    type Item = Vec<u8>;
    type Error = Status;
    fn encode(&mut self, item: Vec<u8>, to: &mut EncodeBuf<'_>) -> Result<(), Status> {
        saarthi_proto::prost::bytes::BufMut::put_slice(to, &item);
        Ok(())
    }
}
impl Decoder for Raw {
    type Item = Vec<u8>;
    type Error = Status;
    fn decode(&mut self, from: &mut DecodeBuf<'_>) -> Result<Option<Vec<u8>>, Status> {
        use saarthi_proto::prost::bytes::Buf;
        let mut out = vec![0; from.remaining()];
        from.copy_to_slice(&mut out);
        Ok(Some(out))
    }
}

struct Hub {
    channel: Channel,
    token: String,
}

impl Hub {
    /// The answers and when the last of them came; a stream that goes on is left once it says nothing for a second.
    async fn ask(&self, call: &str, message: Vec<u8>) -> Result<(Vec<Vec<u8>>, Duration), String> {
        let mut grpc = tonic::client::Grpc::new(self.channel.clone()).max_decoding_message_size(usize::MAX);
        grpc.ready().await.map_err(|e| e.to_string())?;
        let mut request = Request::new(message);
        request.metadata_mut().insert("authorization", format!("Bearer {}", self.token).parse().unwrap());
        let path = format!("/saarthi.control.v1.ControlService/{call}").parse().unwrap();
        let began = Instant::now();
        let answer = grpc.server_streaming(request, path, Raw).await;
        // What a hub says of an error may name a session.
        let mut answer = answer.map_err(|e| format!("{:?}", e.code()))?.into_inner();
        let (mut out, mut last) = (Vec::new(), began.elapsed());
        while let Ok(next) = tokio::time::timeout(Duration::from_secs(1), answer.message()).await {
            match next.map_err(|e| format!("{:?}", e.code()))? {
                Some(m) => out.push(m),
                None => break,
            }
            last = began.elapsed();
        }
        Ok((out, last))
    }
}

/// How many fields a message has, not looking into them.
fn top(mut m: &[u8]) -> usize {
    use saarthi_proto::prost::encoding::{DecodeContext, decode_key, skip_field};
    let mut n = 0;
    while !m.is_empty() {
        let (tag, wire) = decode_key(&mut m).unwrap();
        skip_field(wire, tag, &mut m, DecodeContext::default()).unwrap();
        n += 1;
    }
    n
}

fn hashed(name: &str) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    name.hash(&mut h);
    h.finish()
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [addr, token, figures, node, session] = &args[..] else { panic!("ask <hub> <token file> <figures> <node id> <session id>") };
    let token = std::fs::read_to_string(token).unwrap().trim().to_string();
    let hub = Hub { channel: Channel::from_shared(addr.clone()).unwrap().connect().await.unwrap(), token };
    if figures == "delete" {
        let gone = DeleteSessionRequest { node_id: node.clone(), session_id: session.clone() }.encode_to_vec();
        let (answers, _) = hub.ask("DeleteSession", gone).await.unwrap();
        println!("deleted: {}", CommandResponse::decode(&answers[0][..]).unwrap().ok);
        return;
    }
    let mut figures = std::fs::File::create(figures).unwrap();
    let day = 86_400_000;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    // To the day, so that both hubs are asked the same.
    let since = |days: i64| (now / day - days) * day;
    let sessions = |ended| ListSessionsRequest { include_ended: ended, ..Default::default() }.encode_to_vec();
    let history = |limit, before_ms| HistoryRequest { limit, before_ms, ..Default::default() }.encode_to_vec();
    let search = |q: &str| SearchRequest { query: q.into(), ..Default::default() }.encode_to_vec();
    let stats = |by: &str, since_ms| StatsRequest { since_ms, group_by: by.into(), ..Default::default() }.encode_to_vec();
    let stream = |tail| StreamSessionRequest { node_id: node.clone(), session_id: session.clone(), tail, ..Default::default() }.encode_to_vec();
    let about = SessionAboutRequest { node_id: node.clone(), session_id: session.clone() }.encode_to_vec();
    let asks: Vec<(&str, &str, Vec<u8>)> = vec![
        ("the sessions that live", "ListSessions", sessions(false)),
        ("every session", "ListSessions", sessions(true)),
        ("history, 50", "History", history(50, 0)),
        ("history, 50 from two weeks ago", "History", history(50, since(14))),
        ("search, a common word", "Search", search("error")),
        ("search, two words", "Search", search("the test")),
        ("search, a word nobody wrote", "Search", search("qzxqzx")),
        ("statistics, 30 days by account", "Stats", stats("account", since(30))),
        ("statistics, 30 days by project", "Stats", stats("label:project", since(30))),
        ("statistics, all by model", "Stats", stats("model", 0)),
        ("statistics, all by node", "Stats", stats("node", 0)),
        ("about the longest session", "SessionAbout", about),
        ("the longest session, its last 200 lines", "StreamSession", stream(200)),
        ("the longest session, whole", "StreamSession", stream(0)),
        ("what waits", "ListPending", ListPendingRequest::default().encode_to_vec()),
        ("the machines", "ListNodes", ListNodesRequest::default().encode_to_vec()),
    ];
    for (what, call, message) in asks {
        let (mut best, mut worst, mut said) = (Duration::MAX, Duration::ZERO, String::new());
        for k in 0..5 {
            let (answers, took) = match hub.ask(call, message.clone()).await {
                Ok(done) => done,
                Err(e) => {
                    said = format!("FAILED: {e}");
                    break;
                }
            };
            (best, worst) = (best.min(took), worst.max(took));
            if k > 0 {
                continue;
            }
            let bytes: usize = answers.iter().map(Vec::len).sum();
            let many = match call {
                "ListSessions" => ListSessionsResponse::decode(&answers[0][..]).unwrap().sessions.len(),
                "History" => top(&answers[0]), // a row of 0.29's has other fields
                "Search" => SearchResponse::decode(&answers[0][..]).unwrap().hits.len(),
                "Stats" => {
                    let r = StatsResponse::decode(&answers[0][..]).unwrap();
                    for g in r.groups.iter().chain(&r.total) {
                        let t = g.tokens.unwrap_or_default();
                        let f = [g.sessions as u64, g.messages, t.input, t.output, t.cache_read, t.cache_write, g.tool_uses, g.turns as u64, g.active_ms as u64, g.wall_ms as u64];
                        writeln!(figures, "{what}\t{:x}\t{f:?}", hashed(&g.key)).unwrap();
                    }
                    r.groups.len()
                }
                _ => answers.len(),
            };
            said = format!("{many:>7} {:>9} KB", bytes / 1024);
        }
        println!("{what:<42}{:>9.1} {:>9.1} ms {said}", best.as_secs_f64() * 1e3, worst.as_secs_f64() * 1e3);
    }
}
