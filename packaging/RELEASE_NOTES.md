Klue keeps the quota, balance and renewal date of your Egyptian telecom lines in one window, and tells you before anything runs out. It works with WE home internet (DSL), landlines and WE Mobile, Vodafone mobile, and Orange mobile and home internet (DSL) lines.

This is a beta. If something looks off, please open an issue.

## New in 0.8.1
- The recharge a line needs is now what you'll really pay. A mobile line gets 70 of every 100 EGP recharged, so renewing a 120 EGP bundle takes 171.43 rather than 136.80, and what's left in the balance counts for as much more. Home internet and landlines pay 14% VAT, or what WE lists for Ardy 50 and 80. It also says which renewal it's for
- `klue` and `klue-cli` work in a terminal on every system once you've opened Klue: it adds them to your `PATH` by itself. `klue lines` is the same as `klue-cli lines`, and `klue` alone opens the app
- Arch, Omarchy, Fedora and other Linux systems without Debian packages: updates install the `.tar.gz` build instead of downloading a `.deb` nothing can open, asking for the administrator's password when Klue's folder needs it. Klue adds itself to the app launcher, and `curl -fsSL https://klue.wkar.im/install.sh | sh` installs it in one line
- New theme, **Match carrier - Dark**, and every carrier now has a light and a dark look in its own brand colors (Orange used to be dark only)
- The tray's quick view opens faster, most of all the first time and after Klue has been idle
- A WE line with no quota says what it usually is, an expired package, and what to do about it: renew it, or use Salefny
- WE payments say where each one was paid, as WE records it: the My WE app, the WE website, a point of sale, an authorized dealer and so on. In Arabic, their method and channel are in Arabic too
- Klue offers an update only once it's a full release on GitHub. A pre-release, there to be tried first, isn't offered
- In Settings → General → About, Website opens Klue's website and the developer's name opens wkar.im
- A Donate button in About, with the links from the project's sponsor settings on GitHub, so they stay current without a new version
- In Arabic, what's left reads "80.9 جيجا متبقية" everywhere, as on a line's page: Home's cards said "متبقي جيجا"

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
