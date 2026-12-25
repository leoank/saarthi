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
4. Read its notes, which are the commits' subjects, and shorten them. Try a file or two (`nix/portable/smoke.sh <folder>`), and the app on a phone.
5. Publish it there. The first time, take the note *Not released yet* out of `docs/guide/src/install.md` and the lines in
   `setup/app.md`, `quickstart.md` and `README.md` that say so.
6. In `nix/protos.nix` name the new tag in `released`, empty `broken`, set `hash = ""`, run `nix build .#checks.<system>.protos` and put in
   the hash it says. From here on the protos of this release are held.

## When a check of it fails

- `checks.notices`: something new is built in. `nix build .#notices && cp result THIRD-PARTY-NOTICES`; if it says that the app's build files are newer,
  `nix develop .#android -c python3 nix/notices/android.py` first. If it names a licence, read it before it goes into
  `nix/notices/about.toml`.
- `checks.protos`: the change breaks what a released client says. Add beside it, or name the package in `broken` when the release
  breaks it on purpose.
- *Go starts itself in another way now*: see `nix/portable/start.c`, and try the result with `nix/portable/smoke.sh`, as `--version` does not
  start Go.
