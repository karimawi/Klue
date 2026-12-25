# klue-cli

Klue from a terminal: your lines, refreshes, statistics, alerts, Home groups and settings, export and import, the PDF report, and Klue Server with its sub keys and phone widgets. It works on the same lines the app shows, so a change made here shows in the app and the other way round.

```console
$ klue-cli
WE
  Home internet       Home internet  02 2358 4417   80.9 of 165 GB       49%  renews Fri 25 Dec      2 min ago
Vodafone
  My phone            Mobile         010 0128 5532  6,880 of 12,500 MB   55%  renews Mon 28 Dec      2 min ago
  Mom                 Mobile         010 9921 4470  1,200 of 2,000 Flex  60%  renews Mon 21 Dec      2 min ago
```

## Getting it

It comes with Klue 0.8 and later:

From 0.8.1, Klue adds it to your `PATH` the first time you open the app, so in a new terminal `klue-cli` works anywhere, and so does `klue`: `klue lines` is `klue-cli lines`. On its own, `klue` opens the app, where `klue-cli` lists your lines. If Klue moves, open it once from its new place.

- **Windows:** `klue` and `klue-cli` go in `%LOCALAPPDATA%\Klue\bin`, which is added to your user's `Path`. `klue-cli.exe` is also next to `Klue.exe` in the zip.
- **macOS:** they're links to the one inside the app, in `/usr/local/bin`. When only an administrator can change that folder, they go in `~/.local/bin`, which is added to your `PATH` in `~/.zprofile`.
- **Linux:** the `.deb` installs both in `/usr/bin`. The `.tar.gz` and the [install script](../README.md#download) link them in `~/.local/bin`; if that isn't on your `PATH`, it is from the next time you sign in (through `~/.config/environment.d/60-klue.conf`). A `klue` or `klue-cli` of your own there is left alone.
- **Klue Server:** it's in the image, and finds the server by itself:

  ```sh
  docker exec klue-server klue-cli lines
  docker exec -it klue-server klue-cli refresh
  ```

- **From source:** `cargo build --release -p klue-cli`, then `target/release/klue-cli`.

Updating Klue, or Klue Server, updates klue-cli with it. `klue-cli --demo` tries it on made-up lines, like the app's demo; nothing is kept.

## Where it finds your lines

In this order, the first that applies:

1. `--demo` (or `KLUE_DEMO` set): made-up lines.
2. `--key` (or `KLUE_KEY`): Klue Server with that key. A key without the server's address needs `--address` (or `KLUE_ADDRESS`).
3. Inside Klue Server's container: the server itself, with its own key from `KLUE_DATA`.
4. The key `klue-cli server connect` kept.
5. The server the Klue app on this computer follows, with the app's key.
6. The Klue app, while it's open on this computer.
7. Klue's data on this computer, while the app is closed. klue-cli then refreshes lines itself, with the passwords in your system's credential store.

`klue-cli status` says which one it's using and how that's going.

While the app is open, klue-cli asks it rather than working on the same files: the app does what's asked, as if its own windows had asked, and its window updates. The two prove to each other that they're the same user's (with a token the app keeps next to its data, readable only by you) before anything is asked, so another account on the computer can't use your Klue. A Klue older than 0.8 doesn't understand klue-cli: update it, or close it.

When the server is away and the app follows it, klue-cli shows the app's copy of the lines and says so on stderr; changes wait until the server is back.

### Klue's notice

Before Klue signs in to a carrier from a computer for the first time (and after each update), the app asks you to read and accept a short notice: your passwords stay on that computer, Klue isn't an official app, and you use it at your own risk. klue-cli asks the same before it adds or refreshes a line on this computer, and accepting it in either one is enough for both. In a script, accept it once beforehand:

```sh
klue-cli notice            # shows it, and asks
klue-cli notice --accept   # accepts it without asking
```

With Klue Server, the server signs in, so there's nothing to accept on the computers that use it.

## Naming lines

Wherever a command wants a line, any of these will do:

- its nickname, or the start of it: `mom`
- its number, or its last four digits or more: `01099214470`, `4470`
- its carrier, when it has one line: `orange`
- its id, as `--json` gives it

A name that fits several lines gets a list to pick from. Archived lines are found too; a line in use comes first.

Bundles are named by their number in `klue-cli show`, by their name or the start of it, or `main`.

## Commands

`klue-cli help <command>` gives each one's options.

### Lines

```sh
klue-cli                          # the lines (klue-cli lines --all adds the archived ones)
klue-cli show mom                 # plan, balance, renewal, calls and bundles
klue-cli refresh                  # every line, now
klue-cli refresh mom 5532         # these
```

`refresh` waits until the carriers have answered, then says how each line went. When a carrier asks for a captcha Klue can't read, the picture opens and you type what it says. Without a terminal, the captcha is skipped and the line refreshes later.

### Statistics

```sh
klue-cli stats mom                       # this cycle so far: today, a day, when it runs out, day by day
klue-cli stats mom --hours               # the last two days, hour by hour
klue-cli stats mom 2                     # bundle 2 instead of the main one
klue-cli stats mom --cycles              # each cycle, and the last one that's over, day by day
klue-cli stats mom --cycles --pick 3     # cycle 3 from the list
klue-cli stats mom --months --pick 2026-10 --hours
klue-cli stats mom --day yesterday       # one day, hour by hour
```

`--pick` takes a number from the list, `last` (the latest that's over, the default), `current`, or a date in it (`2026-10-15`, or `2026-10` for a month). Days are kept for good, hours for about 13 months.

### Adding and changing lines

```sh
klue-cli add vodafone 01012345678 --nickname Mom
klue-cli add orange 01212345678 --kind internet   # Orange home internet signs in with the My Orange number
klue-cli add we 0223456789 --others               # WE: the home internet's landline, and every other line on the account
klue-cli rename 5532 "My phone"                   # "" takes the nickname off
klue-cli main mom 2                               # bundle 2 leads the card and the alerts; "default" goes back
klue-cli every mom 15m                            # 15m, 1h, 3h, 6h, or "default"
klue-cli move mom 5532                            # Mom goes where 5532 is among Vodafone's lines
klue-cli move --carrier orange we                 # Orange goes where WE is
klue-cli archive mom
klue-cli unarchive mom
klue-cli remove mom                               # asks first; --yes doesn't
```

`add` asks for the password without showing it (`--password-stdin` reads it from a pipe), signs in to check it, and offers the account's other lines (WE and Orange accounts can hold several): `--others` adds them all, `--no-others` doesn't look.

### Alerts

```sh
klue-cli alerts mom                           # what's set
klue-cli alerts mom main --at 20%,10%         # two alerts on the main bundle
klue-cli alerts mom 2 --at 500MB
klue-cli alerts mom off                       # no low-quota alerts on any of its bundles
klue-cli alerts mom --reminder 2d --renewal-day on
klue-cli alerts mom --reset                   # back to the alerts for every line
```

Shares (`10%`) are for data bundles; minutes, units and money alert at an amount. Up to five a bundle.

### Home groups

```sh
klue-cli groups                               # the groups and their cards
klue-cli groups add Family
klue-cli groups pin Family mom                # Mom's card on Family
klue-cli groups pin Family mom --bundle 2     # a card for bundle 2 too
klue-cli groups move-card Family mom 5532
klue-cli groups unpin Family mom
klue-cli groups rename 2 "Work"
klue-cli groups remove Family
```

### Settings

```sh
klue-cli settings                             # all of them
klue-cli settings refresh 3h                  # every line without its own interval
klue-cli settings consolidate off             # each bundle on its own
klue-cli settings taxes on                    # recharge amounts with taxes
klue-cli settings alerts --at 20%,10% --apply # the alerts new lines start with, given to every line
klue-cli settings theme match-dark            # light, dark, match or match-dark; theme, language and clock are the app's on this computer
```

Klue Server keeps the related bundles setting from 0.8 on. With an older one it's each app's own, as in the app: klue-cli changes the one of the Klue app here that follows the server, and without one says so.

### Export, import and the report

```sh
klue-cli export                               # every line, passwords sealed with a passphrase you type twice
klue-cli export mom -o mom.klue
klue-cli export --no-passwords
klue-cli import klue-numbers-2026-12-11.klue
klue-cli report                               # klue-report-<date>.pdf in this folder
klue-cli report --period week --lang ar -o week.pdf
```

Files are only readable by you, and aren't replaced without `--force` (or a yes at the terminal). `-` writes to stdout, or reads from stdin for `import`. In scripts, `--passphrase-stdin` reads the passphrase from a pipe.

### Klue Server

```sh
klue-cli server status                        # version, lines, devices, disk, problems
klue-cli server devices
klue-cli server logs -f                       # the server's log, as it comes
klue-cli server settings                      # name, language, report, proxy, Telegram, email, webhooks
klue-cli server settings name "Home VPS"
klue-cli server settings report --at 21:30 --period cycle
klue-cli server settings proxy on --url socks5://203.0.113.9:1080 --carriers we,orange
klue-cli server settings email on --host smtp.example.com --port 587 --security starttls --username klue
klue-cli server secret telegram-token         # typed without being shown; --stdin reads a pipe
klue-cli server secret email-password
klue-cli server secret webhook-url Discord
klue-cli server telegram-link                 # links a Telegram chat to the bot
klue-cli server test telegram                 # or report, an email destination or a webhook by name
klue-cli server test-proxy
klue-cli server clean
```

Telegram chats, email destinations and webhooks have many settings each; to change those, save the settings as JSON, edit them, and apply them:

```sh
klue-cli --json server settings > settings.json
klue-cli server settings apply settings.json
```

Secrets never appear in either: they're set one by one with `server secret`. The server's log hides its key and anything like a token, as in the app.

### Sub keys

A sub key shows another device some of the server's lines and nothing else: it can't see or change the server's settings or the lines, and it refreshes them only if you let it. Give each person or device their own, and revoke it when it's no longer needed.

```sh
klue-cli server keys                                       # the sub keys and the devices using each
klue-cli server keys add Mom --line mom --line 5532        # prints the key to paste into Klue there
klue-cli server keys add Office --all --refresh            # every line, new ones too, and it may refresh
klue-cli server keys change Mom --add-line orange --refresh on
klue-cli server keys show Mom                              # prints Mom's key again
klue-cli server keys remove Mom
```

On the server itself (`docker exec`), the key printed has the address in `KLUE_ADDRESS`, as the server's own key does. Sub keys need Klue Server 0.8 or later; with an older one, klue-cli says so.

klue-cli with a sub key shows its lines and their statistics, and refreshes them if it may. Changes are refused (exit code 3). When the sub key is the one the Klue app here follows, how amounts and related bundles show can still change: that stays with the app on this computer, as it does in the app.

### Widgets

[Widgets](widgets.md) for a phone's Home Screen, as the wizard in the app makes them: `make` gives the widget a key of its own and prints what to paste into the phone's app: the script for an iPhone's sizes, the link for Android's.

```sh
klue-cli widgets                                           # the widgets, and when each was last fetched
klue-cli widgets make home                                 # remaining quota: tank, in the carrier's colors
klue-cli widgets make home mom 5532 --size large --style poster -o klue-widget.js
klue-cli widgets make mom --usage week --look dark --lang ar
klue-cli widgets make home --size 4x2                      # Android: the link, for Better URL Image Widget
klue-cli widgets preview home --look carrier-dark -o widget.png   # a picture of it, without making one
klue-cli widgets script Mom                                # prints a widget's script or link again
klue-cli widgets remove Mom                                # the phone gets no more pictures
```

`--phone-address` is where the phone reaches the server, if that isn't the address klue-cli uses: `klue.example.com`, or a whole `https://` link behind a reverse proxy. `--link` gives the link for an iPhone's sizes too, and `--json` gives both. `preview` works without a server, too. The rest needs Klue Server 0.9 or later and the server's own key.

### klue-cli's own key

```sh
klue-cli server connect          # asks for the key; --key-stdin reads it from a pipe
klue-cli server disconnect
```

For when klue-cli should use a server that the app on this computer doesn't follow, or with another key (a sub key, say). The key goes into your system's credential store, or a file only you can read when there's none.

## Scripts

`--json` prints JSON instead of text, for every command:

```sh
klue-cli --json lines | jq -r '.[] | "\(.name): \(.main.remaining_pct)%"'
klue-cli --json stats mom --months | jq '.periods[-1].used'
```

What a command did comes back with `"ok": true`. When it fails, it prints `{"error": {"kind": …, "message": …}}` and exits with the code below. A command that did part of what was asked (a refresh where some lines failed) prints its usual JSON, which says what failed, puts the message on stderr and exits with 1.

| Code | Kind | |
| --- | --- | --- |
| 0 | | done |
| 1 | `failed` | the carrier, the server or the app said no, or something else went wrong |
| 2 | `usage` | a line, bundle or option that isn't there, or a question with nobody to answer it |
| 3 | `not_allowed` | the server key is a sub key, and this needs the server's own key |
| 4 | `unreachable` | Klue Server, the internet or the carrier can't be reached |

Nothing waits for an answer without a terminal: where klue-cli would ask (a password, a passphrase, "are you sure?", Klue's notice), it fails with what to do instead (`--password-stdin`, `--passphrase-stdin`, `--yes`, `klue-cli notice --accept`).

Passwords, passphrases and keys are never printed or logged. The only keys klue-cli prints are sub keys, when they're made or asked for with `keys show`, and widgets' keys, inside their scripts.

## Environment

| Variable | |
| --- | --- |
| `KLUE_KEY` | A Klue Server key, as `--key`. |
| `KLUE_ADDRESS` | The server's address, as `--address`. |
| `KLUE_DEMO` | Made-up lines, as `--demo`. |
| `KLUE_DATA` | Inside Klue Server's container: where the server keeps its data and key. |
| `KLUE_PORT` | Inside the container: the server's port, if it isn't 8443. |
| `NO_COLOR` | No colours. They're off anyway when the output isn't a terminal. |
| `RUST_LOG` | What `-v` logs, in detail (`klue_core=debug`). |
