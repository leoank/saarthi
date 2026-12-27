# Notifications

The hub sends a notification when:

- a session is waiting on a **permission** dialog;
- Claude asks a **question**;
- a session finishes a **turn** that took a minute or more, once no agent of it works on it any more;
- a turn **fails**, as at a limit of your account, however soon: with the API's words, and once for the
  same error until something works again in that session. What Claude Code tries again by itself, and your
  own interrupt, are no failures;
- a session has **ended** (exited or was killed);
- one of your Claude rate limits is running out early (**usage**), or a [quota](hub.md#quotas) is nearly used up;
- somebody **shares** an account with you, or no more while a session of yours is under it;
- the **token** of an account of the hub's expires within a month.

They come to the app by a link that it holds to the hub, or through a push server, and to an ntfy topic if you give one.

## To the app, by its own link

This is how the app comes, and it needs nothing more. It holds a connection to the hub in the background, which Android shows as a silent
notification; let it run in the background when it asks, or Android lets it sleep. *hold a link to the hub*, in the settings under *notifications*, turns it off.

## To the app, through UnifiedPush

With that link off the app receives push through [UnifiedPush](https://unifiedpush.org), an open standard in
which a *distributor* app on the phone holds one connection to a push server and hands
messages to the apps registered with it. saarthi uses the **ntfy** app as the distributor,
so no Google services are needed.

1. Install [ntfy](https://ntfy.sh) on the phone (F-Droid or Play Store). By default it
   uses the public `ntfy.sh` server; to use your own, set the default server in ntfy's
   settings. The hub must be able to reach that server.
2. Open saarthi and connect. It registers with ntfy, receives an endpoint URL and gives it
   to the hub.

From then on the hub posts every notification to that endpoint, and saarthi shows it as
its own notification. A permission request carries **Deny**, and **Allow** when its one
line is all of the call; both act without opening the app. On a locked phone *Allow* asks you to unlock it first, and *Deny* does not.
Before Android 12 a notification cannot ask for that, and at a hub of 0.30 it cannot tell whether the line is all: there *Allow* is in the app alone, and *See all* opens it. Tapping any notification opens the session it is about, or
for a usage alert the node's health. If a phone uninstalls the app, the push server
answers 404 or 410 and the hub forgets the endpoint.

## To an ntfy topic

Start the hub with `--ntfy <topic url>`, for example `--ntfy https://ntfy.sh/my-saarthi-7f3c`
or a topic on your own ntfy server, and subscribe to that topic in the ntfy app or the
ntfy web app on any device. These are plain ntfy messages: a title and a body, no
buttons. Pick an unguessable topic name on a public server, since anyone who knows it
can read it.

## Choosing what you get

Turn off a kind on the hub with `--no-notify`, once per kind:

```console
$ saarthi-hub … --no-notify turn --no-notify ended
```

The kinds are `permission`, `question`, `turn` (finished and failed), `ended`, `usage`, `sharing` (an account that is [shared with you](hub.md#sharing-an-account), or no more) and `token`. The setting applies
to every way of delivery.

Which sessions you hear of is up to the hub's policies: a notification about a session
reaches a device only if the policies give it `Notify` on that session, so an app's
sessions can be kept off your phone. See [An app's requests](hub.md#an-apps-requests). By default a session rings for whom it is for: an admin
may read and answer everybody's, and is called by none but their own. Nor does another person's machine tell you of its own login's limits.

## Rate-limit alerts

With `--claude-usage` on a node (see [Rate limits](../using/health.md#rate-limits)), the
hub watches that node's 5-hour, 7-day and 7-day Fable windows and alerts once per window
and reset when one:

| Rule | When | Priority |
|---|---|---|
| reached | the window is at 100% | urgent |
| near | the window passes 80%, and again at 95% | high |
| going fast | a 7-day window is at 20% or more and, at the rate so far, would run out before it resets | high |

For example, three days into a week: "laptop: Claude 7-day limit going fast", "48% used
with 4 days to go; at this pace it runs out in 3 days." Each alert is sent once for a
given window and reset time, even if the hub restarts.
