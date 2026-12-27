# The Android app

The app runs on Android 8 (API 26) and newer, on arm64 phones. There is no store listing.
A release will bring the app as a file ([Install](../install.md#the-app)); until there is one, you build it from this
repository and install it with `adb`.

## Build it

Everything the build needs (the Android SDK and NDK, Gradle, a JDK and a Rust toolchain
for Android) comes from the flake's `android` shell. It is several GB the first time.

```console
$ git clone https://github.com/leoank/saarthi && cd saarthi
$ nix develop .#android
$ cd android && gradle assembleDebug
```

The build compiles the Rust client core for arm64 Android first, then the app. The APK
lands at `android/app/build/outputs/apk/debug/app-debug.apk`.

## Install it

Enable USB debugging on the phone (Settings, About phone, tap *Build number* seven times,
then Developer options, *USB debugging*), connect it, and from the same shell:

```console
$ adb install -r app/build/outputs/apk/debug/app-debug.apk
```

`-r` keeps the app's data, so upgrading the same way keeps your hubs.

A second app stands beside it for trying the design as it is built: `gradle assembleDusk` makes
*saarthi dusk* (`app/build/outputs/apk/dusk/app-dusk.apk`), with an id, hubs and settings of its own.
Both can hold a link to the hub, and then both notify: turn *Hold a link to the hub* off in one.

## Connect

The phone has to reach the hub. Either install the
[Tailscale](https://tailscale.com/download) app and join the hub's tailnet, or give the
hub a tailnet auth key in saarthi and let the app join that tailnet itself (see
[On the hub's tailnet](#on-the-hubs-tailnet)). Then open saarthi.

Every start shows saarthi's wheel and name in a terminal's cells, and under them a boot log on
black while the app connects: the app, the phone and the
core, the settings, the network, the push distributor, the hub and each of its nodes, one
line per step as it happens. When the hub answers, the app goes on to its sessions. When
it does not, the log ends in a `[FAILED]` line with the reason, and *Retry* or *Settings*.

The first time there is no hub yet, so the app goes on to *Settings*, with four ways in.

**Join by an invite**, from 0.31 on. The hub's page shows one under *clients*, *invite a phone or a laptop*; so does `saarthi invite client` on
a computer whose `saarthi` may invite ([The first invite](hub.md#the-first-invite)). Point the phone's camera at the code and open the link in saarthi, or
copy the link and tap **paste its link** in the settings. The app asks the hub what the invite is and shows which hub it is, as whom you join and
what the phone will be called there, which you say yourself when the invite does not. Nothing is joined, and the invite is not spent, until you
tap *join*: any page or message can open such a link, so look at the hub's address first. The phone makes its own token and tells the hub only
its hash; the link is good once and for as long as it says. A hub that you have already stays beside the new one.

- *This invite was used, or is over*: ask for another. The hub does not say which of the two it was.
- *The hub did not answer*: it may have let the phone in all the same. Try again, or open the same link again: the phone asks for the same and joins once.
- *… is not reached*: the phone is on no network that has the hub. An invite made with the hub's tailnet key can take the phone there
  ([On the hub's tailnet](#on-the-hubs-tailnet)). The app asks you first, as whoever made the link may have made that network too, and would see
  this phone on it. After *not now* nothing of it stays on the phone; if you had let it go there, the device stays in that tailnet's list until it is removed there.

**Pair with a QR code**, with a token that is there already. On a machine with saarthi and `ctl` set up for the hub, run

```console
$ saarthi ctl pair --phone-token-file ~/.config/saarthi/phone.token \
    --address http://hub:7700 --name home --tailnet-key-file ~/tailnet-phone.key
```

with the token file holding one of the hub's client tokens for the phone (not `ctl`'s
own, so each keeps its name), the address as the phone reaches the hub (`ctl`'s own hub
by default), and the tailnet key only if the app is to join the hub's tailnet itself.
It checks the token against the hub first, then prints a QR code. Point the phone's
camera at it and open the link in saarthi: the hub appears in *Add a hub*, filled in, for
you to look at and save. The code holds the token: show it to your phone and no one
else. Without a camera at hand, `--link` prints the link as text too; copy it to the
phone and tap **paste its link** in the settings.

**Try the demo.** A recorded session, to look around the app before there is a hub: a
small fix to a failing test, with its tool calls, diff and reply. Nothing in the demo
reaches a hub; adding a hub leaves it.

**add a hub** by hand:

- **Address**: `http://<hub's tailnet name or address>:7700`, for example
  `http://hub:7700`; `http://` is added if you leave it out.
- **Client token**: the token from one of the hub's client-token lines (just the token,
  not the name).
- **Name**, optional: what the app calls the hub; its host name without one.
- **Tailnet key**, optional: a tailnet auth key, for the app to reach the hub through a
  tailnet device of its own.

*save and connect* connects and opens the sessions. Everything stays on the phone.

## Settings

*settings*, under the *more* tab, has four parts, *general*, *agents*, *yajna* and *machines*. *search settings*, over the tabs
there, finds one by its name, by what it does or by another word for it (*dark* finds the theme), switches it if it is on or off, and opens it if
not. A word at the
right says how a thing is set: a tap switches what is *on* or *off*, and the rest opens. In *general*:

- **Hubs**: every hub you have added, with a leaf beside the one the app connects to and how that
  connection stands. Tap another to switch to it; the arrow at its right opens it to be changed, and
  *remove this hub* there forgets its address and token. *add a hub* adds another, for example a second hub
  or the same hub at another address; *paste its link* takes an invite, or
  what `saarthi ctl pair --link` prints. Where two of them lead to one address, each says *as* whom you are there.
- **Look**: the theme, one of four: *dusk* (a black without colour, the default), *soot* (a little
  warmer), *lac* (red in the shade and the leaves) and *day* (the light one); and whether a pane's name
  stands in Hindi beside the English, or in English alone.
- **Notifications**: whether the app holds a link to the hub for them, and Android's leave to do so while the
  phone sleeps.
- **About**: the app's and the core's versions and the phone.

In *agents*: the [Claude accounts](hub.md#claude-accounts), the [usage](../using/statistics.md), whether code,
changes and output wrap instead of scrolling sideways, and whether every step shows. In *machines*: the
[keys over the keyboard](../using/terminal.md) of a shell. *yajna* has none yet.

## On the hub's tailnet

The Tailscale app holds one tailnet at a time. To reach a hub on another one, or without
the Tailscale app at all, give the hub an auth key: the app then joins the hub's tailnet
itself, as a device of its own for that hub (ADR-0049).

1. In the hub's tailnet admin console, *Settings → Keys*, make a **pre-approved** auth
   key, not ephemeral. Reusable or not: the app keeps it to log in again if the tailnet
   ever logs the device out, so a one-off key then needs replacing.
2. In saarthi, edit the hub (or add it) and paste the key under **tailnet key**. The address
   is the hub as its tailnet names it, for example `http://saarthi-hub:7700` for a hub
   serving with `--tailnet` ([On several tailnets](hub.md#on-several-tailnets)).
3. **This phone's name there**, optional: the phone's machine name there, `saarthi-<phone model>`
   by default.

The boot log then shows `Joined tailnet as <device name>` before connecting. The key is
stored on the phone encrypted with a key held by the Android Keystore, and so is each hub's client
token. Android backs up nothing of the app and moves nothing of it to a new phone: invite that one
anew. Removing the hub
forgets the key and the identity; the device stays in the tailnet until you remove it in
the admin console. A hub without a key is reached through the phone's own network as
before.

If joining fails, the boot log says why within a few seconds, or after 45 s at the most:
the key was not accepted (revoked, expired or used up), the device was removed from the
tailnet or expired, or the tailnet's admin has to approve it. Once the phone has joined, it
uses its saved identity and never looks at the key again, so a new key alone would not help:
saving the hub with a different key gives the phone a new identity, which joins with it;
*join the tailnet anew*, where the hub is changed, does the same with the key it
has. The old device stays in the tailnet until you remove it there, and the new one may be
named with `-1` until then.

## Notifications

After connecting, the app asks for permission to show notifications. They come by the link that it holds to the hub. With that off
they come by a push server, for which you need the **ntfy** app on the phone too: see [Notifications](notifications.md).
