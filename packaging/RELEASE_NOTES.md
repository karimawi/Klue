Klue keeps the quota, balance and renewal date of your Egyptian telecom lines in one window, and tells you before anything runs out. It works with WE home internet (DSL), landlines and WE Mobile, Vodafone mobile, and Orange mobile and home internet (DSL) lines.

This is a beta. If something looks off, please open an issue.

## New in 0.9.1
- Make widgets in Klue Server's Telegram bot: send /widget, or press the button under a line. It's the app's wizard in one message, with a picture of your own lines that changes with every button, and it ends with the script or the link right on the phone that needs it. Each chat makes widgets of the lines you share with it and no others
- Widgets on Android from a link. Scriptable for Android was slow and stretched the picture, so the wizard now uses Better URL Image Widget, free on Google Play, with steps for each of its settings. If the corners show, add &corner=0 to the link
- Get the link to your phone with a QR code: press Show QR code on the wizard's last page and scan it. It stays hidden until you do, since the widget's key is in it
- Newer iPhones may have refused to connect to Klue Server because its certificate was valid for a century. Phones now get one within Apple's limit, and the server renews it by itself. Your key and the scripts you've made stay the same
- Lock Screen widgets can be Tank or Poster in the wizard, each shown as it will look, and the colors stay open for the same script on the Home Screen
- A widget's colors change only when a line drops below one of its alert limits, as in the app. If it's on track to run out before it renews, the widget says so and keeps its colors
- Text in the smaller widgets no longer overlaps. Long amounts, money you owe and long names each keep to their own space, which showed most at 4 × 3 with several lines
- `klue-cli widgets` prints the link for Android's sizes, and for an iPhone's with `--link`
- The widget guide has apps to try on Android, how to put a domain in front of the server, and what to check when a widget works on one iPhone and not on another
- The bot's wizard, the new certificate and the widgets' pictures come from the server, so update yours to 0.9.1 too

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
