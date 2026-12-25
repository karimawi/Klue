# Widgets

Your lines on your phone's Home Screen or Lock Screen. Klue Server draws the picture, and a free app on the phone fetches it, so there's no Klue app to install there.

![Klue's widgets: tank and poster, remaining quota and usage](screenshots/widgets.png)

You need [Klue Server](server.md) 0.9 or later. Without it the wizard still shows you every widget, but there's nothing for the phone to fetch from while your computer is off.

## Making one

Click the widget button at the top of a line or of a Home tab, or go to **Settings → Widgets → Make a widget**. The preview beside the options is your own lines, drawn as the phone will show them, and it changes with every choice.

1. **What it shows:** iPhone or Android, remaining quota or usage, and which lines.
2. **Look:** the style, the colors, the size and the language.
3. **Connection:** the server's address, as the phone reaches it. Klue checks that your server answers there.
4. **Your phone:** copy the script (on Android, copy the link or scan its QR code), and follow the steps. The page says so when your phone has fetched the widget.

Settings → Widgets lists the ones you've made and when each was last fetched. **Script** or **Link** gives you a widget's again, and **Revoke** stops it.

## From Telegram

With Klue Server's [Telegram bot](server.md#telegram) you can make one on the phone itself, from Klue Server 0.9.1 on. Send `/widget`, press **🧩 Widget**, or press **Make a widget of it** under a line.

It's the same wizard in one message: a picture of the widget that changes with every button, then the server's address. At the end you get the script as a file, or the link with a button that copies it, and a message once the phone has fetched the widget.

A chat makes widgets of the lines it sees and no others. If you stop sharing a line with the chat, or unlink it, its widgets stop showing that line too. `/widget` lists the chat's widgets, to get a script again or revoke one, and they're in Settings → Widgets with the chat's name.

## What there is

**Remaining quota** shows what's left, each add-on, rollover and gift that's part of it, the line's balance and when it renews. **Usage** shows what you've used, on a chart, for today, the last 7 days, this cycle, past cycles or months.

| Style | |
| --- | --- |
| Tank | The widget fills up like a tank: the level is what's left |
| Poster | One big number, and a bar |

Each comes in **Light** and **Dark**, in Klue's colors, and **Carrier** and **Carrier, dark**, in the line's carrier's.

A tank turns to its warning colors when the line drops below one of its alert limits, as it does in the app. Anything else, like running out before the renewal, is said in words with a sign beside them, and the colors stay as they are.

| Size | Where | Lines |
| --- | --- | --- |
| Small, Medium | iPhone Home Screen | 1 |
| Large | iPhone Home Screen | Up to 6 for remaining quota, 1 for usage |
| Lock Screen, round or wide | iPhone Lock Screen, in the phone's own colors | 1 |
| 2 × 2, 4 × 1, 4 × 2 | Android, in Home Screen cells | 1 |
| 4 × 3 | Android | Up to 6 for remaining quota, 1 for usage |

## On an iPhone

The script is for [Scriptable](https://scriptable.app), which is free on the App Store.

1. Get the script to the phone: send it to yourself, or, with iCloud Drive on your computer, save the file into its Scriptable folder. A script from the Telegram bot is already there: open the file, tap **Share**, then **Save to Files**, and pick the Scriptable folder in iCloud Drive.
2. In Scriptable, tap **+** and paste it (a file saved to iCloud Drive is already there). Run it once to see the widget.
3. If the iPhone asks to let Scriptable find devices on your local network, allow it.
4. Touch and hold the Home Screen, tap **Edit**, then **Add Widget**, and pick Scriptable in the size you want. Tap the widget while you're still editing, and choose the script.

One script works at every size: the widget takes the size you add. The script asks for a new picture every 15 minutes; iOS decides when it really happens, and can take longer.

## On Android

The wizard gives you a link for [Better URL Image Widget](https://play.google.com/store/apps/details?id=com.yktp.betterurlimagewidget), which is free on Google Play and shows the picture at a link.

1. Get the link to the phone: press **Show QR code** and scan it, or send the link to yourself. Copy it there rather than opening it. From the Telegram bot, press **Copy the link**.
2. Touch and hold the Home Screen, open **Widgets**, and add Better URL Image Widget. It opens its settings.
3. Set these:

   | Setting | What to choose |
   | --- | --- |
   | URL | Paste the link |
   | Accept untrusted SSL certificates | On, unless the server has [a domain](#a-domain) |
   | Scaling | One that fits the whole picture. "Fill and Center", which it starts with, cuts its edges off |
   | Update Schedule | How often it asks for a new picture. It starts with every hour |
   | Update on screen unlock | On for a new picture each time you unlock the phone. The app then keeps running, shows a notification and uses more battery |

4. If Android asks to let the app find devices on your local network, allow it.
5. Back on the Home Screen, touch and hold the widget and stretch it to the size you picked: it starts at 1 × 1.

If the corners show as a square around the widget, add it again with `&corner=0` at the end of the link: the picture then fills its corners, for Android to round.

The QR code and the link have the widget's key in them, so anyone who has one can see the widget. If one gets out, revoke the widget in Settings → Widgets.

### Other apps

Any app that shows a picture from a link will do. These may not accept the server's own certificate, so they probably need a [domain](#a-domain):

| App | Price | Good to know |
| --- | --- | --- |
| [Web Image Widget](https://play.google.com/store/apps/details?id=com.ibuffed.webimagewidget) | Free | Tap twice to refresh. Last updated in 2023 |
| [KWGT](https://play.google.com/store/apps/details?id=org.kustom.widget) | Free, with ads | A widget maker: add an image with the link as its source. More work, and web images can be slow to refresh |
| [Tasker](https://play.google.com/store/apps/details?id=net.dinglisch.android.taskerm) | Paid | A task with Widget v2 and an Image, run every 15 minutes |

These are other people's apps. If one shows the widget badly, please [open an issue](https://github.com/karimawi/klue/issues) and say which app and phone it is.

Klue 0.9.0 gave Android a script for Scriptable for Android. Widgets made that way keep working.

## The server's address

The phone has to reach the server wherever it is.

- **A VPS:** its public address, with the port: `203.0.113.7:8443`.
- **A computer at home:** an address such as `192.168.1.20` works on your own Wi-Fi only. Away from home the widget keeps its last picture for 6 hours, then says it can't reach the server. A VPN on both, such as Tailscale, makes it work everywhere.
- **A domain:** write the whole link, `https://klue.example.com`. See below.

Klue Server makes its own certificate. The app checks it against the server's key, but Scriptable can't, so it's told to accept any certificate. Someone who controls the network the phone is on could then read the widget's key, and with it see that widget's lines as pictures, until you revoke it. With a domain that has a real certificate, the script leaves the phone's checks on.

### A domain

With a domain and a certificate every phone trusts, widgets work in apps and on phones that refuse the server's own certificate, and on networks that let only the usual web port through. You need a domain or subdomain that points to the server, and ports 80 and 443 free on it.

[Caddy](https://caddyserver.com) gets the certificate and renews it by itself. This is the whole Caddyfile, for Caddy on the same machine as Klue Server:

```
klue.example.com {
	@widgets path /widget.png /v1/ping
	reverse_proxy @widgets https://127.0.0.1:8443 {
		transport http {
			tls_insecure_skip_verify
		}
	}
}
```

It passes on the widgets and `/v1/ping`, to test with, and nothing else. Skipping the check is fine here, as the connection never leaves the machine. If Caddy runs in Docker too, put both on one Docker network and write the Klue container's name instead of `127.0.0.1`.

Open `https://klue.example.com/v1/ping` on the phone. Once it says `ok`, make the widget again with `https://klue.example.com` as the address. The Klue apps on your computers stay on port 8443 with the key they have.

Leave `KLUE_ADDRESS` on the server as it is and type the link in the wizard: that address also goes into the server's key, and the apps can't connect through a proxy.

## Keys

Each script has its own key, made by the server. It gets pictures of that widget's lines and nothing else: no sign-ins, no settings, no refreshing, no other lines. Anyone with the script can see those lines, so don't share it, and revoke it in Settings → Widgets when a phone is lost or sold.

## Changing a widget

The choices are at the top of the script, each with what it takes, so you can change them there. To use one script for several widgets, set only what differs in the widget's **Parameter** field:

```
look=dark&type=usage&by=week
```

| Option | Takes |
| --- | --- |
| `line` | A line's name, number or id, or several with commas between them, from the lines the widget was made with |
| `type` | `quota`, `usage` |
| `by` | For usage: `today`, `week`, `cycle`, `cycles`, `months` |
| `style` | `tank`, `poster` |
| `look` | `light`, `dark`, `carrier`, `carrier-dark` |
| `size` | On Android: `2x2`, `4x1`, `4x2`, `4x3`. An iPhone widget has the size you added |
| `lang` | `en`, `ar` |

## Without the script

The picture is at `/widget.png` on the server, for any app that shows a picture from a link. Put the widget's key in an `Authorization: Bearer` header or, if the app takes only a link, in the link:

```
https://klue.example.com/widget.png?key=<the widget's key>&style=poster&look=dark&size=4x2
```

What the link leaves out is as you chose it in the wizard, and `size` takes the iPhone's too: `small`, `medium`, `large`, `circle`, `rectangle`. `scale`, from 1 to 6, is how sharp it is: 3 if left out. `corner` is how round the corners are, from 0 to 60: Android sizes are 26 if left out, and the iPhone's 0, since iPhones round widgets themselves. Most such apps need an address with a certificate phones trust: see [A domain](#a-domain). The server's own key is refused in a link, since links end up in histories and logs.

## From a terminal

[klue-cli](cli.md#widgets) makes the same scripts and links:

```sh
klue-cli widgets make home --style poster --look dark -o klue-widget.js
klue-cli widgets make home --size 4x2     # Android: the link
```

## When something's wrong

| The widget says | What to do |
| --- | --- |
| Can't reach Klue Server | Open `https://<the address>/v1/ping` in the phone's browser. If that fails too, the address or the network is the problem. If it says `ok`, the app doesn't accept the server's own certificate: turn that on in it, or use [a domain](#a-domain) |
| This widget's key was revoked | Make the widget again. One made in the Telegram bot also stops when its chat is unlinked or no longer sees its lines |
| There's no line … for this key | The Parameter field names a line this widget wasn't made with |
| Klue has a round and a wide widget for the Lock Screen | The space above the clock takes text only. Add it below the clock |

### It works on one iPhone and not on another

When the same script works on one iPhone and another can't even open the address in Safari, one of these is usually why:

- **The server is older than 0.9.1.** Its certificate was valid for a century. Apple's limit is 825 days, and newer versions of iOS can refuse a longer one without a way to go on. [Update the server](server.md#updating): phones then get a certificate within the limit, and the script stays the same.
- **The iPhone is managed** by a company or a school (Settings → General → VPN & Device Management). A management profile can refuse every certificate that isn't publicly trusted, which only [a domain](#a-domain) gets around. It can also allow only some websites, or send everything through the company's VPN, which doesn't reach an address at home. The people who manage the phone decide that, not Klue.
- **It isn't really the same network:** a guest Wi-Fi, a VPN or iCloud Private Relay on one of the phones.

To tell them apart, open these in Safari on the iPhone that doesn't work:

| Open | If it fails |
| --- | --- |
| `https://1.1.1.1` | The phone may not open addresses without a name. Use a domain |
| `https://self-signed.badssl.com`, then **Show Details → visit this website** | With no way to go on, the phone refuses certificates like the server's. Use a domain |
| `https://<the address>/v1/ping`, on Wi-Fi and then on mobile data | If both of the others opened, the address, the port or the network is the problem, or the server is older than 0.9.1 |

Give each person a widget of their own rather than the same script: then you can revoke one without stopping the other.
