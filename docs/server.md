# Klue Server

Klue Server is Klue running on your own VPS, in a Docker container. It checks your lines
around the clock, sends alerts and reports through Telegram, email and webhooks, and keeps
every computer you use Klue on in step. Everything is set up from the app; the server has no
web page and no config file to edit.

## Running it

```sh
docker run -d --name klue-server --restart unless-stopped \
  --log-opt max-size=10m --log-opt max-file=3 \
  -p 8443:8443 -v klue-data:/data ghcr.io/karimawi/klue-server:latest
docker logs klue-server
```

The daily report goes out by the container's clock, `Africa/Cairo` unless `-e TZ=…` says
otherwise. `-e KLUE_ADDRESS=203.0.113.7:8443` puts the address in the key, so the app only
needs the key.

On its first start the server makes three things and keeps them in `/data`:

- a **key**, which is what the app asks for;
- a **certificate** for HTTPS, made by the server itself, so no domain or reverse proxy is
  needed;
- a **vault key**, which seals the saved passwords.

`docker logs` shows the key in a box, with the line to paste into the app. The key carries
the certificate's fingerprint, so the app checks it's talking to this server and no other,
even over a bare IP address. Anyone with the key can use the server, so it's treated like a
password: `klue-server new-key` makes a new one, and every device has to be given it again.

That certificate never changes, so it's valid for a century, and Apple's devices refuse any
that lasts longer than 825 days or isn't marked for servers. Phones and browsers therefore
get a second one, valid for a little over a year, which the server makes again two months
before it runs out. It names the address in `KLUE_ADDRESS`, when there is one. The server
tells them from Klue's apps by the list of HTTP versions they send as they connect, which
the apps leave out.

## Updating

Everything the server keeps is in `/data`: its key and certificate, the vault with the saved
passwords and secrets, the lines and their history, the settings and the devices. The
`docker run` line above puts `/data` in the `klue-data` volume. An update replaces the
container and keeps the volume, so the key stays the same, every app reconnects by itself,
and settings from an older version are brought up to date when the new one starts. While it
restarts, the apps show the server as away and keep the changes made in them until it's
back.

On the VPS, this does it all:

```sh
curl -fsSL https://raw.githubusercontent.com/karimawi/Klue/main/crates/klue-server/update.sh | sudo bash
```

The script reads how the server was started from its container, so it doesn't matter if that
wasn't with the line above: another port or `KLUE_PORT`, the data in a folder on the machine
or in a volume Docker named itself, another `KLUE_DATA`, a container name of your own, extra
networks, limits and labels all carry over. It shows what it found and the version it would
update to, and asks before going on. Then it:

1. makes the new version's container beside the old one, without starting it, and checks it
   has the same options;
2. stops the server and backs its data up to `klue-backups` in the home folder (`/root` with
   `sudo`), as a `.tar` file only its owner can read;
3. starts the new version with the same data, and checks it answers with the same key and
   certificate;
4. removes the old container and its image. The volume or folder the data is in stays as it
   is.

If the new version doesn't start, or starts without the server's key, the old one is put back
with its data as it was, and the script shows what the new one printed. Stopping the script
with Ctrl+C puts it back too. Data that was inside the container itself moves to a volume of
its own, `klue-data`.

A server pinned to a version (`klue-server:0.7.0`) moves to the newest, pinned the same way.
One that Docker Compose started is updated through Compose, so it stays Compose's; when the
compose file names a version, the script offers to change it there, and keeps a copy of the
file beside the backup. `sudo` can go where your user can run `docker`.

Options go after `bash -s --`:

```sh
curl -fsSL https://raw.githubusercontent.com/karimawi/Klue/main/crates/klue-server/update.sh | sudo bash -s -- --dry-run
```

| Option | What it does |
| --- | --- |
| `--dry-run` | Shows what it found and the `docker create` line it would use, and changes nothing |
| `--name NAME` | The server's container, when there's more than one |
| `--version 0.7.1` | That version instead of the newest |
| `--image IMAGE` | Another image: a mirror, or one built on the machine |
| `--no-pull` | Uses the image already on the machine, one you built, say |
| `--backup-dir DIR` | Where the backup goes |
| `--keep-old-image` | Leaves the old version's image on the machine |
| `--yes` | Goes ahead without asking, to run it from cron or another script |
| `--force` | Replaces the container even when it's up to date, or when one of its options can't be carried over |

The backup holds the key and the vault key, so anyone who has it can use the server and read
the saved passwords. Keep it private, and delete it once the new version is working.

Update Klue on your computers too. Until a computer is updated, don't change the server's
settings from it: an app older than the server doesn't know the newer settings, and saving
from it would leave them out. Settings → Server says when the server is older than the app,
with the line above to copy.

### By hand

**1. See how the server was started**, since the new container needs the same data and
options:

```sh
docker inspect klue-server --format '{{range .Mounts}}{{if .Name}}volume {{.Name}}{{else}}folder {{.Source}}{{end}} -> {{.Destination}}{{println}}{{end}}'
docker inspect klue-server --format '{{range .Config.Env}}{{println .}}{{end}}'
docker port klue-server
```

- `volume klue-data -> /data`: use `-v klue-data:/data`, as above.
- `volume` followed by a long string of letters and digits: the server was started without
  `-v`, and Docker named the volume itself. Use that name: `-v <that name>:/data`.
- `folder /some/path -> /data`: use `-v /some/path:/data`.
- The second command also lists the image's own `PATH`, `KLUE_DATA` and `TZ=Africa/Cairo`.
  Pass again only a `KLUE_ADDRESS=…`, or a `TZ` other than `Africa/Cairo`, with `-e`.
- Keep the port the third command shows: `8443/tcp -> 0.0.0.0:8443` is `-p 8443:8443`.

**2. Get the new version:**

```sh
docker pull ghcr.io/karimawi/klue-server:latest
```

**3. Back up.** Stop the server and copy its data out:

```sh
docker stop klue-server
docker cp klue-server:/data ./klue-backup-$(date +%F)
chmod 700 ./klue-backup-$(date +%F)
```

The copy holds the key and the vault key, so anyone who has it can use the server and read
the saved passwords. Keep it private, and delete it once the new version is working.

**4. Replace the container**, with what step 1 showed:

```sh
docker rm klue-server
docker run -d --name klue-server --restart unless-stopped \
  --log-opt max-size=10m --log-opt max-file=3 \
  -p 8443:8443 -v klue-data:/data ghcr.io/karimawi/klue-server:latest
```

`docker rm` removes the container, not its volume: the data stays where it was.

**5. Check it.** `docker logs klue-server` shows the same key as before, and the new version
in the "Klue Server starting" line; `docker exec klue-server klue-server version` prints the
version too, from 0.7.1 on. In the app, Settings → Server shows the new version and
Online; the lines, their history, the Telegram chats, email and webhooks are as they were.

```sh
docker logs klue-server
```

**6. Tidy up.** `docker image prune -f` removes the old image.

With Docker Compose, `docker compose pull` then `docker compose up -d` does steps 2 and 4,
keeping the volumes the compose file names.

### Going back

If the new version misbehaves, the previous one can run again with the backup made before
updating. Use the backup rather than the data as it is now, since the new version may have
changed the files. Each version's image is tagged with its number; put the version you had
in place of `0.6.0`, and your backup's folder in place of `klue-backup-2026-11-29`:

```sh
docker stop klue-server
docker rm klue-server
docker create --name klue-server --restart unless-stopped \
  --log-opt max-size=10m --log-opt max-file=3 \
  -p 8443:8443 -v klue-data:/data ghcr.io/karimawi/klue-server:0.6.0
docker cp ./klue-backup-2026-11-29/. klue-server:/data
docker start klue-server
```

The script's backup is a `.tar` file named after the version it was made on, which is the one
to go back to. In place of the `docker cp` line above, it goes in with:

```sh
docker cp -a - klue-server:/ < /root/klue-backups/klue-server-0.6.0-20261129-104500.tar
```

Anything changed after the update (a line added, a setting saved) isn't in the backup, so
it's gone after going back.

### What loses the data

- `docker volume rm klue-data`, `docker volume prune` and `docker system prune --volumes`
  delete the volume, and `docker compose down -v` deletes a compose file's volumes.
- `docker rm -v` on a server started without `-v` deletes the volume Docker made for it.
- Starting the new container with another `-v`, or none, starts an empty server with a new
  key; the app then says the server's certificate isn't the key's. Nothing is lost yet: stop
  and remove that container, and start it again with the right `-v`.

## One space, on the server

Once connected, the server is where the lines live. The app looks the same as before (Home,
carriers, dashboards, the Add wizard) but the server signs in and refreshes, and the app
shows what it found. Lines aren't split between "local" and "cloud": every computer shows the
same lines, and they're refreshed once, by the server, however many computers look at them.

The same key works on any number of devices at once. Settings → Server shows how many are
connected right now.

### Connecting

Settings → Server → Connect:

1. The server's address (`203.0.113.7` or `klue.example.com`, with `:8443` unless it's on
   another port) and the key. A key with the address in it fills the address in. Klue checks
   that the address answers with the key's certificate, and that the server takes the key,
   before going on.
2. A name for the server, shown in the title bar and messages ("Home VPS"). A new server
   also takes this computer's language and time format for its messages.
3. What's copied. Everything on this computer goes to the server: every line with its
   password, history, alerts, nickname, refresh interval and archived state, the Home tabs,
   the carrier order and the alert settings for all numbers. If the server already has lines
   (another computer connected first), the two are merged: a line on both keeps the newest
   reading and both histories.
4. Whether this computer keeps the passwords too (on by default; see below).

Nothing is deleted from this computer. Its data stays as it was, set aside, so connecting can
be undone exactly (see below).

### The title bar

Connected, the title bar shows a cloud icon before "Synced 2 min ago". Its tooltip:

> You set up Klue Server on **Home VPS**. All refreshes happen over there, and only the final
> data is pulled to this device.

When the server can't be reached, the icon is crossed out, the text reads "Offline · showing
10:42" (when the server last answered) and **Refresh here** takes the place of Refresh all.
The tooltip says how many changes made here are waiting. Clicking the cloud opens Settings →
Server.

### When the server can't be reached

This computer keeps a full copy of what the server last sent (the mirror), so Klue opens and
shows the last data whether or not the server answers. While it's away:

- **Refresh here** signs in from this computer, as Klue did before the server. It needs the
  passwords: with "Keep passwords on this computer" on (the default), the server gives each
  computer the passwords of lines it hasn't got, over the pinned connection, and they're
  kept in that computer's credential store. Turned off, they're removed from this computer
  and the lines wait for the server.
- Changes made here (renaming, alerts, Home tabs, the refresh interval, adding or importing
  lines) show at once and wait in a queue on this computer, kept on disk across restarts.
  They're sent in order once the server answers, before anything is fetched from it, so
  nothing made here is overwritten.
- When the server is back, readings taken here go to it. The newest reading of a line wins
  and the history samples are merged, so the graphs have no gap. Alerts shown here are marked
  as sent, so the server doesn't send them again.

When it's this computer that has no internet, Klue says so rather than blaming the server:
when the server doesn't answer, Klue tries a bare connection to a few public DNS resolvers,
and if none answers either, the title bar reads "No internet" with a wifi-off sign, Settings →
Server says the server isn't to blame (and leaves out the docker commands), and Klue connects
again as soon as the internet is back. Its usual retries go on all the same, so a network
that blocks the check can't hold it up; behind a proxy there's no telling, and the check
always says the internet is there.

The server does the same for itself. A refresh that finds no internet on the VPS leaves the
line as it was rather than marking it failed, the refreshes wait, and the lines that waited
go first once it's back. Settings → Server shows "No internet on the server", and adding a
line says that rather than that the carrier couldn't be reached.

### Switching back to this computer

Settings → Server → **Switch back to this computer**, at any time:

- **Bring everything here** (the default): the server's current lines, passwords, history,
  Home tabs and settings are copied to this computer, which refreshes on its own again.
  Lines added from other computers come too.
- **Go back to how this computer was** before it connected (shown with the date), dropping
  what changed on the server since. Offered while that copy is kept.

Then, either way:

- the server's address, key and the mirror are removed from this computer;
- "Also erase everything on the server" (off by default) deletes the lines, passwords and
  Telegram, email and webhook settings from the server. It says how many other devices are
  connected, since they lose them too.

## Sub keys

The server's key opens everything: every line and every setting. To show someone some of the
lines and nothing else (a parent's line on their laptop, the shop's lines on the computer
there), give them a sub key: Settings → Sub keys → **New sub key**, with who it's for, the
lines it shows and whether its computers may refresh them. Copy the key and paste it into
Klue on their computer, in Settings → Server, as with the server's own key.

A computer with a sub key:

- shows its lines, with their history and statistics, as the server checks them, and
  nothing else of the server's: not its other lines, its settings, its devices or its log;
- can't rename, archive, remove, add or import lines, or change their alerts or the Home tabs
  the server keeps; the app leaves out what it can't do, and the server refuses it anyway;
- refreshes the lines only if the sub key lets it (**Can refresh its lines**), and a refresh
  it asks for covers only its lines;
- never gets the passwords, so it can't refresh by itself while the server is away;
- keeps its theme, language, time format, VAT and **Related bundles** settings to itself;
- keeps its own lines set aside, as when connecting with the server's key, and gets them
  back with **Disconnect**.

Changing a sub key's lines reaches its computers at their next sync; **Revoke** shuts them
out at once, and they say the key was refused. Settings → Sub keys shows which devices use
each key, and Settings → Server → Devices which key each device uses. Alerts and reports still
go only where the server's channels send them.

Sub keys need Klue Server 0.8, and Klue 0.8 or later on the computer that uses one. They can
be made with [klue-cli](cli.md#sub-keys) too:

```sh
docker exec klue-server klue-cli server keys add Mom --line 4470
```

## Widgets

The server draws widgets for a phone's Home Screen and Lock Screen: `GET /widget.png`, a
picture of some lines in the style, colors and size asked for. **Settings → Widgets → Make a
widget**, or the widget button on a line or a Home tab, walks through the choices with a live
preview and ends with a script for an iPhone's app, or a link for an Android's. The
[Telegram bot](#telegram) has the same wizard. [widgets.md](widgets.md) has the steps for
each phone, the options, and what to do when a widget doesn't show up.

Each widget has a key of its own, kept with the sub keys. It opens `/widget.png` for its own
lines and nothing else on the server, and revoking it stops the widget at once. Widgets need
Klue Server 0.9.

## Settings

Settings gets sections down the side. The first five are always there; the server ones
appear once a server is connected.

| Section | Holds | Kept on |
| --- | --- | --- |
| General | Theme, language, time format, launch at startup, tray | This computer |
| Alerts | Alert settings for all numbers, and which channels each kind of alert goes to | Server when connected |
| Data | Export and import | — |
| Widgets | Making widgets for a phone, and the ones made | Server |
| Server | Connect, or: status, name, devices, health, storage, uptime, proxy, switch back | Server |
| Telegram | Bot token, linked chats, and each chat's lines and what it gets | Server |
| Email | The mail server, and destinations: each with its addresses, lines and what it gets | Server |
| Webhooks | Discord, Slack, Google Chat, Teams, ntfy, any URL; each with its lines and what it gets | Server |
| Reports | The period, the daily report's time, the language | Server |
| Sub keys | Keys that show other computers some of the lines | Server |

Refresh interval and carrier order also move to the server, since the server is what
refreshes. So does **Recharge amounts** (Settings → General): the recharge a line needs to
renew is shown without taxes, as carriers price their packages, or as what you'll pay, and
the server's messages and reports follow it. On a mobile line 70 of every 100 EGP recharged
reach the balance, so a 120 EGP bundle takes 171.43; home internet and landlines pay 14% VAT
on top of the price. What's already in the balance had its taxes taken, so it counts for as
much more. A WE line can have other payments besides its package, like a router's rent. The
recharge then has two amounts, the package's and theirs ("Recharge 395.00 EGP + 10.00 EGP +
taxes"), and messages, line images and reports list what they're for. In a JSON webhook they
are the line's `other_payments`, and `recharge_needed_egp` includes them. Amounts owed (a
borrowed bundle) come from the carrier with VAT, so without taxes they're shown with it
taken off. A server older than 0.7 isn't sent it, since it would refuse the change; once
updated, a server skips any change it doesn't know rather than refusing the rest. **Related
bundles** (Settings → General) is shared the same way: **Together**, the default, shows
add-ons, rollovers and gifts inside the bundle they add to, in a brighter shade on its bar,
and alerts on what they add up to.

Settings from 0.6 are carried over when the server starts: the alerts and daily report set
for Telegram as a whole go to each linked chat, email's recipients become one destination,
and the lines picked for reports become each chat's, destination's and webhook's lines (which
now decide their alerts too).

### Server

Not connected, the section explains what the server is and shows the `docker run` line with a
copy button, then the connect form. Connected but unreachable, it says why (nothing answered,
another certificate, or the key refused) and shows `docker start klue-server` and `docker logs
klue-server` with copy buttons, and **Try again**. A refused key can be entered again there,
after `klue-server new-key`.

Connected, it shows:

- the name (editable), address and version, with an update notice if the server is older
  than the app, and the line that [updates it](#updating) to copy;
- **Health**: OK, or what's wrong (lines failing to refresh, a channel failing to send, the
  disk filling up);
- **Uptime** since the container started, and the time of the last refresh;
- **CPU** and **Memory**: how busy the whole VPS is and how much of its memory is in use. The
  container shares the machine's kernel, so it reads these from `/proc` with nothing more to
  set up;
- **Devices**: how many are connected now, and the ones seen in the last 30 days with when;
- **Storage**: what the server keeps and the space left on the disk, with **Clean up now**
  ([Storage](#storage));
- **Proxy** for carrier requests (below);
- Keep passwords on this computer; Switch back to this computer.

Changes to the server's settings, on any of its sections, are saved together with **Save**
at the bottom of the dialog, which shows while there are any. **Send a test** saves first.

### Proxy

Carriers may one day refuse requests from abroad. The server can send carrier requests
through a proxy: HTTP, HTTPS or SOCKS5, with a username and password if needed, for all
carriers or only the chosen ones. **Test** reaches each chosen carrier through it and shows
how long it took. Only carrier requests use it; Telegram, email and webhooks don't.

## Alerts

The server decides when an alert is due, so it's sent once whatever the number of computers.
Each kind of alert (a bundle running low, a renewal coming up, renewal day) can go to:

- **Desktop**: every connected computer that has the app open shows it, as now;
- each linked **Telegram** chat, each **email** destination and each **webhook**, for the
  lines it has ([below](#lines-for-each-chat-destination-and-webhook)).

Settings → Alerts → **Where alerts go** has a row for each, with a switch per kind.

A bundle can alert at several points: 20% and then 10%, say, or 5 GB and then 1 GB, each an
amount in the bundle's unit or a share of it. Each one alerts once a cycle. A drop that passes
several at once sends one alert, for the lowest. The line's Alerts dialog has **+** for
another and × to remove one; the dashboard marks each on the meter. "Alerts for all numbers"
in Settings takes extra shares too, for new lines and **Apply to all numbers**.

## Lines for each chat, destination and webhook

Each linked Telegram chat, each email destination and each webhook has its own lines: every
line by default (and new ones as they're added), or the ones picked under **Change**. It gets
alerts for those lines only, and its daily report has those lines only. A Telegram chat also
sees only its lines when it asks: Home, the carriers, a line, its graph, **Refresh now**,
`/refresh` and the full report. Destinations that share the same lines share one PDF.

## Lines that couldn't be refreshed

When a line's last refresh failed, a caution sign shows beside it on Home, in its tab and
next to its name, with what went wrong and when it was tried. The images, the PDF report,
Telegram's captions, the daily email and webhooks carry it too, with the same words.

The same sign shows on a WE home internet line that won't work until its landline (WE Ardy)
is renewed, with what to recharge the landline by. Klue checks the landline with every
refresh of the internet line, when the WE account can see it. Its state (`active`, `ended`
or `suspended`) is the line's `landline` in a JSON webhook. A landline that can only receive
calls isn't counted as stopped: WE ties the internet to a suspended one.

## Telegram

1. Make a bot with @BotFather and paste its token. The server checks it with Telegram before
   keeping it, and Settings shows the bot's name.
2. Klue shows a link (`t.me/<bot>?start=<code>`) and a QR code, good for 15 minutes. Opening
   it and pressing Start links that chat, and it appears in Settings by itself. Only linked
   chats get answers; anyone else is told the bot is private. More chats can be linked the
   same way, and removed from Settings.
3. Each chat has its own lines, alerts and daily report switch in Settings → Telegram. A new
   chat gets every line and the alerts, and no daily report until it's turned on.

The bot sends alerts as set up, and the daily report if it's turned on. It also has a menu:

- **Home**: the first Home tab as an image of its cards, the same cards as the app's Home,
  with a short summary under it, and buttons for the other tabs.
- **WE**, **Vodafone**, **Orange**, **e&** (the carriers with lines): asks which line, with a
  button per line, then shows that line: an image of its numbers and bundles, the renewal
  date, the balance, and buttons for **Usage graph**, **Refresh now**, a widget of the line
  and **Back**.
- **Full report**: the PDF report, as a file.
- **Widget**: a wizard for a widget of the chat's lines, in one message whose picture follows
  every button. It ends with the script as a file, or the link on Android. The server first
  tries the address it's given. Later it lists the chat's widgets, to send a script again or
  revoke one. The chat a widget was made in is kept with its key, and the widget shows only
  what that chat still sees: unlinked, it gets nothing.

Commands: `/home`, `/report`, `/widget`, `/refresh`, `/help`. Messages use the server's language and
Telegram's formatting (bold figures, bars drawn with ▰▱, links), so they read well in the
chat list and the notification as well as in full.

If WE asks for a captcha the server can't read, it's sent to the linked chats ("Reply with the
code") and to any open app.

## Email

Email is for alerts and the daily report only. The mail server is set once: SMTP host, port,
security (TLS, STARTTLS or none), username, password and sender. Then any number of
destinations, each with a name, its addresses, its lines, what it gets (alerts, the daily
report) and its own **Send a test**: the family's address with the home internet, say, and
yours with everything.

The daily report goes at the chosen time in the server's time zone: the container's `TZ`,
`Africa/Cairo` unless set otherwise. Settings → Reports shows which. Its body is a table of
the destination's lines: what's left of the main bundle, the share left, when it renews, and
the balance. The PDF report of the same lines is attached.
Plain text is sent alongside the HTML for clients that don't show HTML.

The email for a bundle's last alert, the lowest of its points or its only one, is marked as
high importance, which Outlook, Apple Mail and Thunderbird show. Gmail has no such mark.

## Webhooks

Any number, each with a name, a kind, its URL, its lines and what it gets (alerts, the daily
report):

| Kind | Sends |
| --- | --- |
| Discord | Embeds in the carrier's colour, posted as **Klue** with Klue's picture, the footer "Sent by Klue"; the daily report attaches the PDF |
| Slack | Block Kit sections with fields |
| Google Chat | A card with Klue's logo in the header |
| Microsoft Teams | An Adaptive Card (Workflows webhook) |
| ntfy | Title, tags and a click-through to the line; the daily report attaches the PDF |
| Any URL | A documented JSON body, signed with HMAC-SHA256 in `X-Klue-Signature` if a secret is set |

## Reports

The PDF report has a summary page (its lines, what's left, renewals, balances) and a page per
line: its bundles, balance and renewal, the graph of what was left over the period, and usage
per day, with the average and the day it runs out at that rate. It's in the server's
language, Arabic laid out right to left.

Settings → Reports picks the period (this billing cycle, 7 days or 30 days) and the daily
report's time. Which lines a report has depends on where it goes: each chat, destination and
webhook gets its own. **Save a report** makes one of every line now and saves it on this
computer.

## Storage

The server keeps little, and keeps it from growing:

- pictures and PDF reports are made in memory when they're asked for, and never written;
- history thins out as it ages (every reading for two days, then one an hour to 14 days, then
  one every six hours) and goes after 62 days;
- what each bundle used is kept apart from the history, as statistics: a number a day, kept
  for good, and one an hour, kept for about 13 months. Every cycle and month is built from
  them, so a year of a line's statistics is a few kilobytes;
- devices not seen for 90 days are forgotten;
- the server's own log is kept in memory, the last 2,000 lines;
- what's left behind (a write cut short, copies of a file that couldn't be read) goes once a
  day, keeping the newest copy of each file. **Clean up now** in Settings → Server → Storage
  does it at once.

Docker keeps what the server prints, too, and by default never trims it. The `docker run`
line above caps it at three files of 10 MB. A container started without them gets them from
the [update script](#updating), which keeps its data, or by being replaced the same way by
hand ([steps 1, 3 and 4](#by-hand)).

The update script removes the old version's image. Pulling one by hand leaves the old one
behind, and `docker image prune -f` removes it.

## The server's log

`docker logs klue-server` shows what the server does: devices connecting, settings saved,
refreshes and the lines that failed, alerts and where they went, reports sent, chats linked.
Started with `--debug`, the app's console shows the same lines among its own, in time order,
each with a cloud. The key, every secret in the vault (bot token, mail password, proxy
password, webhook addresses) and anything shaped like a token or a password in an address are
hidden before a line is printed or kept. The key's banner at start-up is the one exception: it's
printed on its own, for `docker logs`, and never kept for the console.

## klue-cli on the server

The image has [klue-cli](cli.md), which finds the server it runs next to by itself:

```sh
docker exec klue-server klue-cli                      # the lines
docker exec -it klue-server klue-cli refresh          # -it, to type a captcha if one comes up
docker exec klue-server klue-cli server status
docker exec -it klue-server klue-cli server keys add Mom --line 4470
```

It uses the server's own key from the data folder, so it can do anything the app can. Sub
keys it prints carry the address in `KLUE_ADDRESS` (see [Running it](#running-it)), or none.

## Branding

Everything the server sends says where it came from, with "Klue" linking to
<https://klue.wkar.im>:

- messages (Telegram, email, webhooks): **Sent by Klue**;
- reports and images: **Generated by Klue**, with the date and the server's name.

## Security

- The key is a long random secret; the app sends it over HTTPS to a certificate it pins. Each
  computer keeps it in its credential store (or, with none, in `server.json`, readable only
  by its owner).
- Passwords on the server are sealed with XChaCha20-Poly1305 under the vault key. That
  protects copies and backups of the data file, not someone who controls the VPS: the server
  has to be able to read the passwords to sign in by itself.
- Telegram, SMTP and webhook secrets are kept in the same vault, and never appear in the log
  or in what the server says about a failing channel.
- A sub key is as long and random as the server's own, and is checked on every request:
  the server answers a sub key's computers with its lines only, and refuses everything else
  it asks for, whatever the app sends.
- A widget's key gets pictures of its lines and nothing else. It may come in the link, for
  apps that take only one; the server's own key is refused there. The phone's script can't
  check the server's own certificate, so on a network someone else controls that key could be
  read: see [widgets.md](widgets.md#the-servers-address).
- The server only makes requests to carriers, and to Telegram, mail servers and webhooks the
  user set up, and tries the address someone gives the bot's widget wizard. It never contacts
  klue.wkar.im or anything else.

## How it's built

All in this repository, one Cargo workspace, one version number:

| Crate | Holds |
| --- | --- |
| `klue-core` | Carriers, the data model, history, alerts, export files |
| `klue-engine` | Lines, passwords and refreshing: what `Shared` in the app did, for the app and the server alike. Changes to the data are `Op`s, applied the same way on both |
| `klue-client` | Talking to the server: the pinned HTTPS client the app and klue-cli share |
| `klue-report` | The images, the PDF report and the widgets, drawn as SVG |
| `klue-server` | The server: HTTPS API, sync, channels, scheduler; and its Dockerfile |
| `klue-app` | The app, with the local engine or the server behind the same `Snapshot` |
| `klue-cli` | Klue from a terminal ([cli.md](cli.md)): the server, the open app, or the engine itself |

### Sync

The app reads a `Snapshot` and redraws when a revision counter moves, local or not. Connected:

- `GET /v1/events` is a server-sent event stream: new revisions, lines refreshing, alerts for
  the desktop, captchas to solve.
- On a new revision, `GET /v1/sync?epoch=<epoch>&rev=<rev>` returns what changed: the lines
  changed since then without their history, the history samples recorded since, each line's
  statistics from the first day that changed, removed lines, and the Home tabs and settings if
  they changed. The first sync, one after a long gap or after the server restarted (a new
  epoch) sends everything; a sub key's epoch carries the key and its version too, so a changed
  key starts over. History samples are merged by time, so sending one twice does no harm.
- Changes go up as `POST /v1/ops`; the app applies them to the mirror at once, and the next
  revision confirms them. While the server is away they wait in `server-queue.json`.

Other calls: verify and add a line, refresh, other lines on an account, import and export
(used to copy everything up and down), the passwords of given lines, readings taken
offline, server settings and secrets, the proxy test, test messages, a report, health,
storage clean-up, the log (`GET /v1/logs?after=<line>`, for the console), sub keys
(`GET` and `POST /v1/keys`, `PUT` and `DELETE /v1/keys/{id}`), and erase. A sub key may only
use health, sync, events, the report and, when it's allowed to, refresh, each limited to its
lines; anything else answers 403. A widget's key may only `GET /widget.png`, which is outside
`/v1` as it's for phones: it answers a PNG, or a line of text saying what's wrong.
