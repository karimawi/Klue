Klue keeps the quota, balance and renewal date of your Egyptian telecom lines in one window, and tells you before anything runs out. It works with WE home internet (DSL), landlines and WE Mobile, Vodafone mobile, and Orange mobile and home internet (DSL) lines.

This is a beta. If something looks off, please open an issue.

## New in 0.9.0
- Widgets for your phone. Your lines on an iPhone or Android Home Screen, or the iPhone's Lock Screen, drawn by Klue Server: what's left with its add-ons, gifts, balance and renewal, or your usage on a chart, for today, the last 7 days, this cycle, past cycles or months
- A wizard makes them: the widget button on a line or a Home tab, or Settings → Widgets. Pick the lines, a style (Tank or Poster), light, dark or the carrier's colors, and a size, and a preview of your own lines follows every choice. It ends with a script, everything already set in it, to paste into a free app on the phone: Scriptable on iPhone, or the separate Scriptable for Android. It tells you when your phone has fetched the widget
- A large widget can show up to six lines at once
- Each widget has a key of its own that gets its picture and nothing else. Settings → Widgets lists them, gives you a script again, and revokes one at once
- `klue-cli widgets` makes the same scripts from a terminal, and saves previews
- WE lines that pay for more than their package, like a router's rent or installment, say so. The recharge is given in two parts, "Recharge 395.00 EGP + 10.00 EGP + taxes", and what the second part is for is listed under the balance with its price and when it's due. Before, Klue counted the package alone
- Home internet stops when the landline it runs on isn't renewed. When your WE account can see that landline, Klue checks it too, and says "The internet won't work until WE Ardy is renewed" with what to recharge it by. It shows on the line, on Home, in the tray's quick view, on widgets, in the server's messages and reports, and in `klue-cli`. If the landline isn't on your account, WE doesn't let Klue see it
- Widgets need Klue Server 0.9, and a server has to be on 0.9 to read the two WE changes above: update yours too. "More about widgets", on the wizard's last page, has the steps for each phone and what to do when a widget doesn't show up

<!-- The app's update dialog stops here. -->

## Downloads

| System | File |
| --- | --- |
| Windows 10/11 (64-bit) | `Klue-…-windows-x64.zip`: unzip and run `Klue.exe` |
| macOS, Apple Silicon | `Klue-…-macos-arm64.dmg` |
| macOS, Intel | `Klue-…-macos-x64.dmg` |
| Ubuntu / Debian 22.04+ | `Klue-…-linux-x64.deb`: `sudo apt install ./Klue-…-linux-x64.deb` |
| Other Linux | `curl -fsSL https://klue.wkar.im/install.sh \| sh`, or `Klue-…-linux-x64.tar.gz` (needs X11 or Wayland, and `libxkbcommon-x11` on X11) |

## First launch

The builds aren't code-signed yet, so your system will warn you the first time:

- **Windows:** "Windows protected your PC" → **More info** → **Run anyway**.
- **macOS:** drag Klue to Applications and open it. When macOS refuses, go to **System Settings → Privacy & Security** and click **Open Anyway**. If it says the app is damaged, run `xattr -dr com.apple.quarantine /Applications/Klue.app` once.

Passwords stay in your system's credential store (Windows Credential Manager, macOS Keychain, Secret Service on Linux). On macOS a new version may ask to use them the first time: choose **Always Allow**.

Klue is unofficial and not affiliated with any carrier. Use it at your own risk.
