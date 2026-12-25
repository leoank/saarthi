# ADR-0108: An account is a provider's, one table says what each provider needs, and a harness says which accounts it takes

Status: proposed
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
| `acp:codex` | `api-key` of `openai` |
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

## Alternatives considered
- **An account with a secret for each provider**, as Pi's `auth.json` is: one name to pick, and Pi could change provider freely. But usage, windows, defaults, policies and what a person may use are all by account, and each would have to become by account and provider.
- **The key given to the node, in Pi's environment**: the plan's way out had no route worked. One does. It would undo ADR-0051 for the kind of secret that costs money.
- **A gateway that others make** (LiteLLM and such) behind the hub: many providers at once, and one more service that holds every key. The table is three rows.
- **Loopback for every harness**: one kind of route. It is out of reach in seatbelt, and any process of the machine may knock on it.
- **Any base address as an account's setting**: a local model or a proxy with no release of ours. It lets whoever may edit an account send its secret anywhere. A local model needs no secret, so it needs no account either: that is `local`.
- **A provider's OAuth login at the hub** (a ChatGPT plan in Pi or Codex): it refreshes, and a second copy revokes the first (ADR-0018, ADR-0039). Such a login stays the machine's own, `local`.
- **A subscription's token in Pi**, which has a way for it: against the terms as I read them.

## Consequences
- Policies on `UseAccount` hold as they are, for every provider.
- An API key has no quota that stops it: a session left running spends money. The provider's own limit on the key is the guard, and the guide has to say so. saarthi counts and does not stop.
- The owner needs keys of his own at each provider for a session of Pi's through the hub. With `local` it needs what his `~/.pi` has.
- `event.v2`'s `Usage`, `control.v2`'s `Harness` and `Nodes.Set`, and `node.v2`'s `ClaudeApi` change. All are of the cut-over's release; if that is out before, they are additions beside what is there.
- ADR-0100's trait gains `takes`, and its `api_env` a route that is a socket or a URL.
- **Not known, for want of a key**: what each provider's real answers carry in their headers; what OpenAI's and Google's lists of models say, and how to leave out those that cannot talk; whether Pi reaches OpenAI over a WebSocket for some models, which would not
  go through the extension; whether `/v1/` for OpenAI needs more paths for Codex. The columns `openai` and `google` of the table are from the experiments' stand-in and the providers' documentation as I know it. Each is to be tried with a key before its row ships.
