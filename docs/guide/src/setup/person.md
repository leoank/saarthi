# Adding a person

Somebody else can use your hub with machines of their own, and see [nothing of yours](hub.md#what-a-member-sees-of-the-others). This is the
whole way, for `ana`. You need 0.31 on the hub and the hub's [admin page](hub.md#the-admin-page), where all of it can be done. For the commands
below you need a client of your own that is no machine's, as the one that comes with a machine invites nobody and shares nothing: [how to have one](node.md#1-joining-the-hub).

## 1. Invite her

On the page, *people*, *invite a person*: `ana`, *member*; or `saarthi ctl admin onboard ana`. Send her the link. It works once, for a day, and registers a passkey; the page it opens says as whom, and at which hub. The page is hers too then: her
machines and clients, the accounts she may use and how full they are.

## 2. Her laptop

She invites it herself on the page, *machines*, *invite a machine*, once she has signed in. Or you do it for her:

```console
$ saarthi invite machine anabook --person ana            # the link is good for ten minutes; --for 24h for longer
```

Send it to her by a way that only she reads: whoever has it first is in, and she is told if that was not her. She installs [saarthi](../install.md), starts the node as a
service, which waits, and joins:

```console
$ saarthi join
Paste the invite's link: …
```

From then on `saarthi ls`, `saarthi start` and `saarthi tui` work there as her. If she is on no network that has the hub, see [the tailnet's key](node.md#1-joining-the-hub).

## 3. An account

Her sessions run on her laptop's own Claude login, if there is one. For one of yours, open it on the hub's page under *accounts* and take *share it*: whom, and how much. Or say first how much of it is hers, then share it:

```console
$ saarthi ctl set-quota work --person ana --percent 20    # of its week
$ saarthi ctl share work ana
```

Her phone tells her. On her side it is there at once, but nothing uses it unasked: a session of hers runs on her machine's own login, and she is told so as it starts, with the account that she could pick. She makes it the usual one of her machine, or names it at each start:

```console
$ saarthi accounts
work  ank's  expires 2027-12-26  five_hour 18%  seven_day 36%
$ saarthi ctl default-account anabook work
$ saarthi start anabook ~/work/app "fix the failing test" --wait
```

What she sees of it, and what you do, is in [Sharing an account](hub.md#sharing-an-account).

## 4. Her phone

She invites it on the page, *clients*, *invite a phone or a laptop*, and points its camera at the code; [the app](app.md) opens and asks before it joins. It acts as her, on every machine of hers.

## What each of you sees

- **When her quota is used up** her turn ends and says so, with when it starts anew. You raise it with the same `set-quota` and its `--id`, from `saarthi quotas`; she sends the prompt again.
- **As an admin you see her sessions** beside yours: `saarthi ls` says whose each is that is not yours, `--person ana` takes hers alone and `--person me` your own. What they ask is hers to answer, and rings for her alone, though you could answer it.
- **When the hub is away** her laptop [goes on](node.md#when-the-hub-is-away) with sessions on its own login, and those alone.

## When she goes

- **The account alone**: `saarthi ctl share work ana --end`. Her next request under it is refused, whatever it is at, and her limit on it is removed.
- **Altogether**: the page, *people*, her row, *offboard*; or `saarthi ctl admin offboard ana --yes`. Her passkeys, clients, machines and apps stop at once, and what was shared with her or was hers. What ran on her laptop is over on your
  record. There it may run on, under its own login: `saarthi` on it says *the hub knows this machine no more*, and it is hers.
- Her machines are no more among yours that are away: `saarthi ls nodes --all` has them, and on the page *show revoked*.
- Her sessions stay in your history. The name stays hers: `ana` onboarded again has all of it, so give another person another name.
