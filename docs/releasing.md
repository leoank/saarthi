# Making a release

What the owner does; why it is so is in [ADR-0107](decisions/ADR-0107-a-tag-makes-a-draft-release.md). `.github/workflows/release.yml`
has not run on GitHub yet: the first tag is its trial, and it can make nothing but a draft, which can be deleted.

## Once, before the first

1. **A licence for saarthi.** The repository has none, so nobody but its owner may use what a release gives them. Choose one, add it as
   `LICENSE`, and `license` in `Cargo.toml`. Nothing in `THIRD-PARTY-NOTICES` stands against MIT or Apache-2.0.
2. **The app's key**, one for good: with another key no phone takes an update.

   ```console
   $ umask 077
   $ nix develop .#android -c keytool -genkeypair -keystore saarthi-release.p12 -storetype PKCS12 \
       -alias saarthi -keyalg RSA -keysize 4096 -validity 10950 -dname "CN=saarthi"
   $ nix develop .#android -c keytool -list -v -keystore saarthi-release.p12 | grep SHA256:
   ```

   Keep the file and its password in agenix and once more offline. The second command's line is the certificate, which is no secret.
3. **The environment `release`** on GitHub (*Settings, Environments, New environment*), before the first tag, as GitHub makes an open one
   by itself when a workflow names one that is not there:
   - *Required reviewers*: you.
   - *Deployment branches and tags*: *Selected*, one rule for tags, `v*`.
   - then its two secrets and its variable:

   ```console
   $ base64 < saarthi-release.p12 | gh secret set ANDROID_KEYSTORE_BASE64 --env release
   $ gh secret set ANDROID_KEYSTORE_PASSWORD --env release
   $ gh variable set ANDROID_CERTIFICATE_SHA256 --env release --body "<the certificate, AB:CD:…>"
   ```

   Without these the draft has everything but the app.
4. **Tags that stay**: *Settings, Rules, Rulesets, New tag ruleset*, for `v*`: *Restrict updates* and *Restrict deletions*.
5. **Apple**, only if a file from a browser should start, and the node keep its Local Network permission over an update. It costs
   the Apple Developer Program's yearly fee:
   - join it, and make a certificate *Developer ID Application* (Xcode, *Settings, Accounts, Manage Certificates*); export it as `.p12`;
   - make a key for notarizing in App Store Connect (*Users and Access, Integrations*): the `.p8` file, its id and the issuer's;
   - keep them as the app's key is kept. The workflow has no step for them yet: it has to be written then, with `codesign --options runtime
     --timestamp` and `xcrun notarytool submit --wait`.

## Each time

1. `cargo xtask bump <version>`, commit, `nix flake check`, push `main` and wait for its check.
2. `git tag v<version> && git push origin v<version>`. The workflow refuses a tag that is not the workspace's version or not on `main`.
3. Approve the job *sign* when GitHub asks. The draft is on the releases page once all jobs are done.
4. Read its notes, which are the commits' subjects, and shorten them. Try a file or two (`nix/portable/smoke.sh <folder>`), and the app as it is
   said below: that very file, and not another build of the same commit.
5. Publish it there. The first time, take the note *Not released yet* out of `docs/guide/src/install.md` and the lines in
   `setup/app.md`, `quickstart.md` and `README.md` that say so.
6. In `nix/protos.nix` name the new tag in `released`, empty `broken`, set `hash = ""`, run `nix build .#checks.<system>.protos` and put in
   the hash it says. From here on the protos of this release are held.

## The app, before anybody gets it

0.31.0 went out with an app that ended at every start of a session: it had been looked at, and no session had been begun with it. So each
build that is handed to somebody, a trial of the design too, first does what a day asks of it, on an emulator and against a hub that may
be written to, of the version that the person has:

1. A hub and two nodes of your own, with a stand-in for claude that asks to run a command at one prompt and asks a question at another.
   On one node a launch profile, at the hub an account and a session with the label `project=<name>`.
2. The APK itself on an arm64 emulator, joined to that hub by an invite. If the last release's crashed, that one first: it has to be seen to.
3. `ADB="adb -s <emulator>" python3 android/trial.py <package> --machine <name> --other <name> --account <name> --project <name> --profile <name>
   --asks <prompt> --question <prompt> --answer <choice> --agent pi`. It starts sessions to wait and with a prompt, in another mode and
   model, in a folder that is made, on an account, in a project, in a profile and with another agent; sends a message; forks here and to the
   other machine; ends and resumes; allows and answers. It stops at the first step that ends the app or does not come to its end.
   Then it unfolds the phone and folds it again with each sheet up, with a request that waits and with the keyboard, also while they still move: up to 0.32.0 that ended the app wherever a page had a sheet up, and
   nobody had tried it. `--shells <prompt>` is one at which the stand-in leaves commands running, and `--command <name>` one of the commands that it
   answers `initialize` with, for the menu at a slash.
4. The filters, the page of models and the machines by hand. What the emulator could not try, a real claude for one, is said with the build.

A build that names what Compose makes, the dusk one, is counted as well: `ADB="adb -s <emulator>" python3 android/counts.py <package> --session <title> --sheet <a line of it that opens one> --writes <title of one that goes on writing>`. It goes to and fro between two tabs, the form of a new session and that session's
sheets, and the menu at a slash up and down, and fails if a touch makes or measures anew what was there (ADR-0118). It takes no time, so it holds on every machine; what a phone needs for its first frame after a rest only the phone can say.

An app that was put on with `adb install` runs uncompiled until the phone has had a night on its charger, and stutters more than it will. To
judge it, open it once, close it, and then `adb shell cmd package compile -m speed-profile -f <package>`.

## When a check of it fails

- `checks.notices`: something new is built in. `nix build .#notices && cp result THIRD-PARTY-NOTICES`; if it says that the app's build files are newer,
  `nix develop .#android -c python3 nix/notices/android.py` first. If it names a licence, read it before it goes into
  `nix/notices/about.toml`.
- `checks.protos`: the change breaks what a released client says. Add beside it, or name the package in `broken` when the release
  breaks it on purpose.
- *Go starts itself in another way now*: see `nix/portable/start.c`, and try the result with `nix/portable/smoke.sh`, as `--version` does not
  start Go.
