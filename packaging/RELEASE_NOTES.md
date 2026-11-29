Klue keeps the quota, balance and renewal date of your Egyptian telecom lines in one window, and tells you before anything runs out. It works with WE home internet (DSL), landlines and WE Mobile, Vodafone mobile, and Orange mobile and home internet (DSL) lines.

This is a beta. If something looks off, please open an issue.

## New in 0.7.0
- Under each line's balance, what to recharge before its package renews: the price beyond the balance, plus anything owed. Carriers price packages without Egypt's 14% VAT, so that's how it's shown; Settings → General → Recharge amounts shows it with VAT instead. Klue Server's pictures, reports and messages show it too
- Each Telegram chat, email destination and webhook has its own lines: it gets alerts for those lines and a daily report of those lines only, and a Telegram chat only sees and refreshes the lines shared with it
- Email has destinations: the daily report and alerts can go to several addresses, each with its own lines and its own choice of alerts
- A bundle can alert more than once: at 20% and again at 10%, say, or at 5 GB and at 1 GB. Each alert is sent once a cycle, and the dashboard marks each one on the meter. Alerts for all numbers in Settings can have extra shares too
- A line whose last refresh failed has a caution sign on Home, in its tab and next to its name, saying what went wrong and when. Klue Server's pictures, reports and messages show it too
- Settings → Server → Health shows how busy the VPS's CPU is and how much of its memory is in use, with nothing more to set up on the machine
- Settings → Server → Storage shows what the server keeps and the space left on its disk, with Clean up now. Pictures and reports are never kept, and anything left behind is cleaned up every day
- The command that starts Klue Server now caps Docker's own log at 30 MB; docs/server.md shows how to cap it on a server started before
- Started with --debug, Klue's console shows Klue Server's log among its own, each of its lines with a cloud. Keys, passwords, tokens and webhook addresses never appear in it
- The lines picked for reports in 0.6 become each chat's, destination's and webhook's lines, so their alerts follow those lines too
- Demo mode has a line that can't be refreshed, to show what that looks like

## New in 0.6.0
- Klue Server: Klue in a Docker container on your own VPS. It checks your lines around the clock, even with your computer off, and every computer you use Klue on follows it with one key. Run it, paste its key into Settings → Server, and your lines, their history, Home tabs and alert settings move over. Nothing is deleted from your computer, and you can switch back at any time, bringing everything back or returning to how your computer was
- With a server, the title bar shows a cloud. If the server can't be reached, Klue shows what it last sent, changes you make wait until it's back, and Refresh here signs in from your computer
- A Telegram bot of your own: alerts in your chats, and your lines, their usage graphs and the PDF report whenever you ask
- Daily reports by email, with a table of every line and a PDF of their graphs, and alerts by email
- Webhooks for Discord, Slack, Google Chat, Microsoft Teams, ntfy or any URL, for alerts and the daily report
- Settings has sections down the side: General, Alerts, Data and Server, and with a server, Telegram, Email, Webhooks and Reports
- The server can reach the carriers through a proxy, if they ever refuse requests from abroad

## New in 0.5.0
- Home: the lines you pick, from any carrier, on one page as cards showing what's left and when they renew. A line's card shows its main bundle, and any of its other bundles can have a card too. Make tabs for groups of lines, and drag tabs and cards to put them in order
- WE landlines (Ardy) and WE Mobile lines: their minutes, their bundles, balance and recharges, read through the My WE account of your home internet
- Adding a number is a step-by-step wizard: pick the carrier and the kind of line, then sign in the way its app does. Lines Klue can't read yet (WE Air and WE Gold; Vodafone home internet and USB; e&) show as coming soon
- Signing in to a WE or Orange account finds its other lines too, and offers to add them: a WE account's landline and mobile lines, the home internet linked to an Orange mobile number, or the mobile line behind an Orange home internet account
- Export numbers to a file, one from its Edit dialog or several at once from Settings, with their settings, usage history and, if you like, their passwords sealed with a passphrase. Import the file on another computer to pick up where you left off
- Archived numbers have their own button under Add, and a bin beside Restore removes one
- Dialogs open at the top instead of where the last one was scrolled to
- When Orange says to try again later, home internet tries once more before giving up

## New in 0.4.1
- Archive a number you don't need checked for now: Klue stops refreshing it and hides it, but keeps its password
- Orange mobile lines show every bundle Orange lists: internet add-ons, extras, bonuses, Kart El Kebir units and roaming
- An Orange bundle that renews when you recharge shows as not active until then, without a low-quota alert
- Orange mobile lines show the date the line stays valid until
- Orange home internet counts the double-quota add-on

<!-- The app's update dialog stops here. -->

## Downloads

| System | File |
| --- | --- |
| Windows 10/11 (64-bit) | `Klue-…-windows-x64.zip`: unzip and run `Klue.exe` |
| macOS, Apple Silicon | `Klue-…-macos-arm64.dmg` |
| macOS, Intel | `Klue-…-macos-x64.dmg` |
| Ubuntu / Debian 22.04+ | `Klue-…-linux-x64.deb`: `sudo apt install ./Klue-…-linux-x64.deb` |
| Other Linux | `Klue-…-linux-x64.tar.gz` (needs X11 or Wayland, and `libxkbcommon-x11` on X11) |

## First launch

The builds aren't code-signed yet, so your system will warn you the first time:

- **Windows:** "Windows protected your PC" → **More info** → **Run anyway**.
- **macOS:** drag Klue to Applications and open it. When macOS refuses, go to **System Settings → Privacy & Security** and click **Open Anyway**. If it says the app is damaged, run `xattr -dr com.apple.quarantine /Applications/Klue.app` once.

Passwords stay in your system's credential store (Windows Credential Manager, macOS Keychain, Secret Service on Linux). On macOS a new version may ask to use them the first time: choose **Always Allow**.

Klue is unofficial and not affiliated with any carrier. Use it at your own risk.
