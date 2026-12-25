# Development

## Build and test

```sh
cargo run                    # the app (binary: klue)
cargo run -- --demo          # made-up numbers, nothing saved, no network
cargo run -- --debug         # with a console window showing the whole log
cargo test -p klue-core --no-default-features
cargo test -p klue-app
```

Linux needs `cmake clang pkg-config`; the GUI libraries are loaded at run time (minimal installs may need `libxkbcommon-x11-0`). Windows needs the Visual Studio Build Tools, CMake, LLVM and NASM. macOS needs the Xcode command line tools and CMake.

## Real accounts

```sh
KLUE_DEBUG_DIR=/tmp/klue-debug cargo run --release -p klue-core --example live_check -- accounts.env [--only we2]
```

`accounts.env` holds `TENUMBER`/`TEPASSWORD` and `VFNUMBER`/`VFPWD`, with `2`, `3`... appended for more accounts. Orange accounts use the keys `orange.py` reads: `num1`/`pass1`, `num2`/`pass2`... with the My Orange number and password, and `numN_lnd` for a home internet account, holding the landline it should find. It also reads each account's other lines, as the Add wizard finds them: a My WE account's landlines and WE Mobile lines (through `switchAccount`), or an Orange account's other kind of line. `KLUE_DEBUG_DIR` saves every response with secrets blanked. Keep both out of git: they have names and numbers. WE counts failed sign-ins, and Orange's firewall blocks an address for 15 to 30 minutes after too many sign-ins, so run each account once.

Orange only answers clients that look like its Android app, so its client uses okhttp's TLS fingerprint. A proxy that inspects TLS replaces that fingerprint with its own, and Orange may then answer with "Request Rejected".

Behind a proxy that inspects TLS, point `SSL_CERT_FILE` or `SSL_CERT_DIR` at its CA.

## WE captchas

```sh
cargo run -p klue-core --example we_captcha -- 0223584417 --count 3
cargo test -p klue-core --lib we_model
```

The model is trained in `tools/captcha-model` and ships as `crates/klue-core/assets/we_captcha.onnx`. Real labelled samples live in `crates/klue-core/tests/captchas/`.

## Klue Server

```sh
KLUE_DATA=/tmp/klue-server cargo run -p klue-server -- run --demo   # made-up lines, https on port 8443
KLUE_DATA=/tmp/klue-server cargo run -p klue-server -- key          # the key, for Settings → Server
cargo test -p klue-engine -p klue-server
```

`KLUE_DATA` (`/data` in the image) holds the key, the certificate the apps pin (`cert.pem`), the one for phones (`phones.pem`), the sealed vault and the settings. `KLUE_PORT` changes the port, and `KLUE_ADDRESS` puts the address in the key. `KLUE_TELEGRAM_API` points the bot at a stand-in for Telegram's API, for tests. The daily report follows `TZ`. The image is built from `crates/klue-server/Dockerfile`, from the root of the repository; [server.md](server.md) has the design.

The app keeps its link to a server in `server.json` next to its data, the changes waiting for it in `server-queue.json`, and the data from before it connected in `klue.before-server.json`.

Started with `--debug`, the app asks a connected server for its log every two seconds (`GET /v1/logs?after=<line>`) and puts the lines in its console by time, each with a cloud. The server hides its key and every vault secret before a line is printed or kept (`crates/klue-server/src/logs.rs`), and the app hides the key again on its side.

## klue-cli

```sh
cargo run -p klue-cli -- --demo            # made-up lines, nothing saved
cargo run -p klue-cli -- status            # where it finds the lines, and how that's going
cargo test -p klue-cli -p klue-engine
```

It looks for the lines in the order [cli.md](cli.md) gives. While the app is open, it asks the app over the app's single-instance socket (`crates/klue-engine/src/control.rs`): the app writes a new token to `control-token` (0600) in its data folder at every start, and the two prove to each other that they have it before a request is read. The server's client is the `klue-client` crate, shared with the app. The Docker image builds klue-server and klue-cli together with `--no-default-features`, which keeps the WE captcha model out of the server.

## Releasing

1. Bump `version` in the root `Cargo.toml`.
2. Replace the `## New in X.Y.Z` section of `packaging/RELEASE_NOTES.md` with the new version's changes, and only those.
3. Push a `vX.Y.Z` tag, or run **Actions → Release → Run workflow**.

The workflow builds Windows, macOS and Linux packages and publishes them as a pre-release, or leaves a draft with the build logs if something fails. The release body is `packaging/RELEASE_NOTES.md`. The app's update dialog lists every version from the new one down to the one installed, each with the `## New in X.Y.Z` section of its own release (releases up to 0.7 repeated earlier versions' sections; only the matching one is shown), and nothing after the first HTML comment. So each release lists only its own changes. The updater only offers full releases built from `main`: a pre-release is there to be tried first, and Klue offers it once it's edited into a full release (untick **Set as a pre-release**). The website's download buttons and the README's version badge follow the newest full release too.

The tag also runs **Server image** (`.github/workflows/server-image.yml`), which publishes Klue Server as `ghcr.io/karimawi/klue-server`. To have it on Docker Hub too:

1. On Docker Hub, create a public repository called `klue-server`, and an access token with Read & Write.
2. Here, in **Settings → Secrets and variables → Actions**, add `DOCKERHUB_USERNAME` (a variable or a secret) and the secret `DOCKERHUB_TOKEN`.

Each run then copies the same image to `<username>/klue-server`; without the username, that step is skipped. The workflow labels its images `io.github.karimawi.klue.published`, which is how `update.sh` knows that one from Docker Hub, whose name has no registry in it, wasn't built on the machine.

## iced notes

- No blurred shadows: tiny-skia redraws them unclipped and they pile up.
- Don't use `Text::align_x` on one-line Arabic text; let the container place it.
- In a mirrored row, a Fill-height child placed before content-sized siblings gets no height.
- Canvas text needs a finite `max_width`, or Arabic crashes tiny-skia.
- Under Xvfb, a debug build sometimes draws a click's result only on the next input. Release builds don't; move the pointer before a screenshot.
