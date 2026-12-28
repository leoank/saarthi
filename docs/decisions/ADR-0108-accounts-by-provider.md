# ADR-0108: An account is a provider's, one table says what each provider needs, and a harness says which accounts it takes

Status: proposed; amended by ADR-0116, and below on 2026-12-28
Date: 2026-12-25
Amends: ADR-0039, ADR-0051, ADR-0079, ADR-0092, ADR-0093, ADR-0100

## Context
The hub's accounts are Claude's: a `claude setup-token` token under a name, sent as `Authorization: Bearer` to `api.anthropic.com` for any path under
`/v1/`. The table has had a provider and a kind since the cut-over (section 3.3 of `docs/cleanup-plan.md`), with one value of each. Phase E brings
harnesses that use others: Pi with nearly any provider, Codex with OpenAI's, Gemini CLI with Google's. Three experiments asked what they need, with a stand-in for the
provider and no real key:

- [[EXP-20261225-eza3h0]]: Pi's requests go through a proxy made as the node's, over a unix socket too, by an extension of ours. Its dummy is in one header: `x-api-key` for
  Anthropic, `Authorization` for OpenAI. **A login of the person's own is sent in its place**, unless the extension writes the header. An extension can keep the id of each request.
- [[EXP-20261225-eza01j]]: Pi tells tokens and dollars for each message and nothing of quotas. It can change provider in the middle of a session.
- [[EXP-20261225-fbbhdp]]: Codex and Gemini CLI take a base address and headers over ACP (`authenticate` with `gateway`). It is a URL, so not a socket.

Anthropic's page on the use of credentials (<https://code.claude.com/docs/en/legal-and-compliance>, read 2026-12-25) says that a subscription's OAuth is for "ordinary use of Claude Code and other
native Anthropic applications", and asks for an API key elsewhere.

## Decision
**1. An account has one provider and one kind**: `anthropic`, `openai`, `google`; `oauth-token` or `api-key`. A person with keys at two providers has two accounts. In the
`--accounts` file a line of two words is what it was, an Anthropic `oauth-token`. Three are `<name> <provider> <secret>`, an `api-key`. The admin page asks for the provider.
An `api-key` has no expiry and no reminder unless one is set by hand (ADR-0039's year is a setup-token's).

**2. What a provider needs is a row of one table at the hub**, and no harness's name is in it:

| | `anthropic` | `openai` | `google` |
|---|---|---|---|
| address | `api.anthropic.com` | `api.openai.com` | `generativelanguage.googleapis.com` |
| paths let through | `/v1/` | `/v1/responses`, `/v1/chat/completions`, `/v1/models` | `/v1beta/models/` |
| credential | `oauth-token`: `Authorization: Bearer`; `api-key`: `x-api-key` | `Authorization: Bearer` | `x-goog-api-key` |
| the request's id | `request-id` | `x-request-id` | none known |
| quota windows | the unified headers, of an `oauth-token` | none | none |
| models | `GET /v1/models` | `GET /v1/models` | `GET /v1beta/models` |

A provider is added by a row and a test. One that speaks OpenAI's protocol at another address is a row too, and not a setting of the person's: what the hub sends a secret to is in its code.

**3. The relay is `Api`**, `ClaudeApi` renamed, its rule unchanged (ADR-0051): no secret leaves the hub. Node and hub drop **every** provider's credential headers,
whichever the account's is, so a login of the person's own that comes by is spent on nothing. A path that the account's provider does not have is a 403 that says so.

**4. A harness says which accounts it takes** (`Harness::takes`, a list of provider and kind):

| Harness | Takes |
|---|---|
| `claude-code` | `anthropic`, both kinds |
| `pi` | `api-key` of `anthropic`, `openai`, `google` |
| `codex` (ADR-0116; was `acp:codex`) | `api-key` of `openai` |
| `acp:gemini` | `api-key` of `google` |
| another ACP agent | what its entry in the node's configuration names; nothing when it names none |

**A Claude subscription's token goes to Claude Code alone**, by Anthropic's terms, and is not offered for Pi. A start, a resume, a fork or a switch with an account that the harness does not take
is refused before the node is asked, with the reason `FAILED_PRECONDITION` and the accounts that it does take. The clients' pickers show those alone, from the node's `Harness` message.

**5. A session is on one account, and so with one provider at a time.** Under a hub account Pi is offered that provider's models. A model of another provider is another account: a switch (ADR-0086) that names
the model as well.

**6. The default account is a harness's at a node**, no longer the node's alone: `Nodes.Set` names the harness, and `Harness` in `Node` says its account. What a node has now is
`claude-code`'s. A harness without a default starts under the machine's own login, `local`: for Pi its `auth.json`, which saarthi neither reads nor copies.

**7. The route to the node's proxy** is a unix socket wherever the harness can use one, which is Claude Code and Pi. For ACP agents it is a loopback port of the session's own with a secret of 128 bits in the path.
`Harness::api_env` is told which there is. Under seatbelt loopback is closed, so there an ACP agent under a hub account is refused until phase F has a way in for it.

Pi's extension holds the gate, the route and the dummy: it is written by the node, named with `--extension`, and nothing of the person's `~/.pi` is changed. It writes the
credential's header itself, so the person's own login does not leave Pi.

**8. The default model is the provider's id for it** (ADR-0079), without the harness's own way to write it: Pi's `anthropic/claude-…` is made by the harness from the account's provider.

**9. The models to offer are the account's** (ADR-0093), by the provider's list. Where that says no efforts, as I expect of OpenAI's and Google's, those of the harness (`Caps.efforts`) are offered. A list that
cannot be had leaves the picker with a field to type in.

**10. What is told of use.** Windows, their alerts and the probes (ADR-0032, ADR-0043) are for accounts with windows, now an Anthropic `oauth-token` alone. For an `api-key` the clients show tokens, and dollars where the harness
tells them: the `Usage` fact gains a cost, empty when it is not told, and the hub makes up none. An answer is charged by its request's id (ADR-0092) where the harness gives it, which Pi does by the extension; else by the times of the switches, as now.

**Amended 2026-12-26**, by [[EXP-20261226-rxf7fd]], before anything of it is built:
- **Exact calls, not prefixes** (2, 3). For an `api-key`: `POST /v1/messages`, `POST /v1/messages/count_tokens`; `POST /v1/responses`; `POST /v1beta/models/<id>:streamGenerateContent`, `:generateContent`, `:countTokens`; and each provider's `GET` of its models. A key
  is one for all who use the account, so `/v1/responses/<id>`, `/v1/files` or a batch would be a session's way to another's. An Anthropic `oauth-token` has its `/v1/`, as Claude Code asks for more of it. Codex and Gemini CLI get what they turn out to need, call by call.
- **A provider's word about its key is the hub's own word** (3): in place of a 401, a 403 or a redirect the session gets a 403 of the hub's, in the provider's shape of an error. Whoever owns the account is told, without the provider's text. In any other answer the key is covered with as many `*`, in pieces cut
  anywhere. Of the head of an answer only the named headers go back.
- **The secret is sealed under the provider too** (1): the sealing's associated data is `<name>`, a line end and `<provider>`; of `anthropic` it stays `<name>`. A hub from before this knows no providers and would send every account's secret to Anthropic after a way back; it cannot open one of another provider's, and leaves the account out. A file with a line of three words it does not read at all.
- **Pi's extension** (7) leaves Pi's addresses as they are, as Pi goes by them (Anthropic's threads, OpenAI's cache). Its `fetch` sends what goes to the account's provider over the socket, and **refuses the request of another provider's model**, which would go out with the person's own login. A handler that throws does not stop it.
  The node refuses such a model at `SetModel` as well, before Pi hears of it, and names the model at each resume. Pi is started with `--api-key` and the dummy, `sk-saarthi-proxied` for OpenAI: without a key it starts no turn, and by one that does not begin so it takes itself for signed in with ChatGPT.
- **A quota counts tokens of every provider** (10), by a reader for each shape: OpenAI's input has what was read from the cache in it, Google's output lacks the thinking. Of an answer of OpenAI's that was cut nothing is known but its letters. A quota in per cent of a window is refused for an account that has none.
- **A cost is kept only of a model that Pi has in its list** (10): of another it makes one up from its neighbour's price.
- The call between node and hub keeps its name `ClaudeApi` on the wire (3), as nodes of 0.30 and 0.31 speak it. The provider is the account's, so the hub knows it, and no message changes.

**Amended 2026-12-28: a server of one's own is a provider too**, and the first that is built. The owner has a model of their own (`qwen4-35b-a3b` by vLLM, behind a door on loopback that wants a key), which goes well with Pi on the host and
not at all in a sandbox ([[EXP-20261227-ta95ky]]): there Pi's `models.json` is not, and the address is this machine's, which no sandbox may reach. They were told that it becomes an account on the hub, so that Pi has it in a sandbox and on every machine, with
the key on the hub alone; that its address stands in the hub's configuration file and never on the page; and that ghost001, where the hub is, needs a way to the model, a small change in rebelfleet that is theirs. "go with your plan for the Pi account". What Pi needs for it was tried in [[EXP-20261228-058fy4]].

- **What the file says** (2). `--model-servers <file>`, TOML, read at start by whoever runs the hub, `services.saarthi-hub.modelServers` in Nix. No secret is in it:

  ```toml
  [qwen]                                 # the provider's name: letters, digits, `-` and `_`; none of the three above, nor `local`
  address = "http://127.0.0.1:8767/v1"   # as the hub's machine reaches it; where /chat/completions is
  [qwen.models.qwen4-35b-a3b]            # what the server calls it
  context = 1048576
  output = 32768
  efforts = { off = "none", low = "low", high = "high", xhigh = "xhigh" }  # Pi's levels, as the server says them; none: it has no levels
  # images = true                        # it takes pictures
  ```

  The page and a call can name such a provider for an account, and give the key. They cannot say or change where it is sent. That was the reason against a base address as an account's setting, and it stands: whoever writes this file can read the key anyway.
- **The address.** `https`, or `http` where nobody else is on the way: loopback, or the tailnet (an address of `100.64.0.0/10` or `fd7a:115c:a1e0::/48`, or a name under `.ts.net`). Any other `http` is not taken, as the key would go in the clear. A file with a mistake costs the accounts at its servers and not the hub, as with `--accounts` (ADR-0044): the log says why. No user, query or
  fragment in it. A redirect is not followed, and no proxy of the hub's environment is used.
- **What goes through** (3): `POST /v1/chat/completions`, which the relay asks of `<address>/chat/completions`, and nothing else. Of a session's headers only `content-type` and `accept` go on: the person's own Pi may add others for a provider of that name. The body's `model` has to be one of the file's, as Pi sends any name that it is given;
  another is a 403 that lists them. A 401, a 403 and a redirect are answered in the hub's words, the key is covered in every other answer, and of the head only the named headers go back, as for all since 2026-12-26.
- **Models come from the file, not from the server** (9). Its list has names alone, and Pi needs the context, the longest answer and the levels. A model that is added to the server is added to the file, and the hub started again. `Accounts.Models` gives them with their efforts.
- **Pi is told by our extension** (7), which registers the provider with these models and a dummy, so Pi's `models.json` is not needed and not changed. Requests of a model go over the node's socket by a mark that the extension sets for this provider, not by their host: so a `models.json` of the person's with the same name and another address and key changes nothing.
  Another provider's model is refused by the extension. The node hears what to register with the start: `Account` in `node.v2` gains the provider and its models, which a node before 0.32 does not read, so **a hub asks for a machine of 0.32** for it and says so.
- **Which harness takes it** (4): one that speaks OpenAI's completions. `Harness::takes` has what a provider speaks and the account's kind, and no provider's name: `messages` for Anthropic, `completions` for a server of one's own. Pi takes `completions` with an `api-key`; Claude Code `messages` with both kinds.
- **What it used** (10). Tokens, from the last piece of an answer, with the cached ones taken out of the input. A quota on such an account is in tokens alone; in per cent of a window it is refused. No price and no worth: nobody has a price for it. Of an answer that is cut only the letters are known.
  *Mended the same day, by a review:* a server says its use only to whoever asks for it, so a session that left that out went past its quota. The hub reads the request and **writes it anew**, with `stream_options.include_usage` and nothing else in that; what the server reads is what the hub judged.
  Where no use is told, or whoever asked hangs up, the request counts a token for every three bytes of it, up to what the model reads, and what was written the same way or a token a piece, whichever is more. **That is high on purpose**: a turn of a long conversation that is interrupted counts all of it, though most came from the server's cache.
  The room that a request needs goes by the higher of `max_tokens` and `max_completion_tokens`, times `n`; one with neither by the model's longest answer. One whose limits cannot be read is refused, at Anthropic too where the account has a quota.
- **Half a letter is left out**: JavaScript writes the one half of a letter that it cut in two as `\ud83d`, which no JSON has. Pi leaves them out where it looks for them, and so does the hub in all of a request, as it could be read no more otherwise.
- **Secret and place are read as one** (1, 3), by the same review: a request may wait at a quota for minutes, and its account be revoked meanwhile and another provider's be added by that name. `Accounts::credential` gives a token for Anthropic or a key with its server, and there is no other way to a secret. A request that was judged for one provider is refused when the account has become another's.
- **The server fetches nothing for a session**: it may reach what a sandbox does not. A message is text, and pictures as `data:` where the file says `images`; any other part and every other address is refused. Fields beside the messages go on unread, so a server with one that names an address must not be given to a session that is not trusted with it.
- **How the key is covered**: as it is, with letters escaped as JSON may write them, and in base64. Otherwise encoded, as in hexadecimal or backwards, it is not found: a server that shows its key so shows it.
- **A default** (6) by harness: the machine's account for `claude-code` stays where it is, others stand in a table of their own (`node_accounts`, in 0009, which is on no record yet). Of a harness that has no default a start goes by the machine's own login, as now.
- **What is offered.** Accounts of `anthropic` by `oauth-token`, as ever, and of the servers in the file. The rows of an Anthropic, OpenAI or Google `api-key` wait for a real key to try them with: the page does not offer them, and a line of three words in `--accounts` with one of those names is left out, and the log says that.
- **Room for a login that is one person's** (ADR-0116). Two facts of a row and of nobody's code beside it: whether an account of it may be shared (`shares`), and whether a session may be moved to or from it because a limit was reached (`moves_at_limit`). Both are yes for every row there is. The table of accounts needs no column for such a login: its provider and
  kind say which row it is, and what is sealed is text, so it can hold two tokens as well as one key; that the hub renews it and seals it anew is code to come. **Nothing of it is built.** saarthi moves no session by itself at a limit today, so `moves_at_limit` is only written down here, and comes with the code that would ask it.

## Alternatives considered
- **An account with a secret for each provider**, as Pi's `auth.json` is: one name to pick, and Pi could change provider freely. But usage, windows, defaults, policies and what a person may use are all by account, and each would have to become by account and provider.
- **The key given to the node, in Pi's environment**: the plan's way out had no route worked. One does. It would undo ADR-0051 for the kind of secret that costs money.
- **A gateway that others make** (LiteLLM and such) behind the hub: many providers at once, and one more service that holds every key. The table is three rows.
- **Loopback for every harness**: one kind of route. It is out of reach in seatbelt, and any process of the machine may knock on it.
- **Any base address as an account's setting**: a local model or a proxy with no release of ours. It lets whoever may edit an account send its secret anywhere. A local model needs no secret, so it needs no account either: that is `local`. *That was wrong, seen 2026-12-28*: a sandbox and a second machine have neither the address nor the person's configuration, and the owner's server does want a key. The reason against an address that an account's editor may set stands, so it is in the hub's own file.
- **A provider's OAuth login at the hub** (a ChatGPT plan in Pi or Codex): it refreshes, and a second copy revokes the first (ADR-0018, ADR-0039). Such a login stays the machine's own, `local`. *Open again since 2026-12-27*, as the owner has no other of OpenAI's: what has to be asked is in ADR-0116.
- **A subscription's token in Pi**, which has a way for it: against the terms as I read them.

- **The server's address opened to a sandbox** (ADR-0105), with the key in it: the wall is there for the machine's own addresses, and the key would be the session's to read. It would work on that one machine.
- **The address in the hub's option for each account** (`--accounts`): the file is for secrets, and an account added on the page could have none.
- **The models asked of the server**, with the rest guessed: vLLM says a context in a field of its own, the owner's door leaves it out, and a wrong one has Pi cut a conversation too late.

## Consequences
- A server of one's own is as far away as the hub: with the hub away a session on it waits, as on every account of the hub's, though the model may be on the same machine. `--own-login` is the way then, on the host.
- Policies on `UseAccount` hold as they are, for every provider.
- An API key has no quota that stops it: a session left running spends money. The provider's own limit on the key is the guard, and the guide has to say so. saarthi counts and does not stop.
- The owner needs keys of his own at each provider for a session of Pi's through the hub. With `local` it needs what his `~/.pi` has.
- `event.v2`'s `Usage`, `control.v2`'s `Harness` and `Nodes.Set`, and `node.v2`'s `ClaudeApi` change. All are of the cut-over's release; if that is out before, they are additions beside what is there.
- ADR-0100's trait gains `takes`, and its `api_env` a route that is a socket or a URL.
- **Not known, for want of a key**: what each provider's real answers carry in their headers; what OpenAI's and Google's lists of models say, and how to leave out those that cannot talk; whether Pi reaches OpenAI over a WebSocket for some models, which would not
  go through the extension; whether `/v1/` for OpenAI needs more paths for Codex. The columns `openai` and `google` of the table are from the experiments' stand-in and the providers' documentation as I know it. Each is to be tried with a key before its row ships.
