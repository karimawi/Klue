# Widgets

Your lines on your phone's Home Screen or Lock Screen. Klue Server draws the picture, and a small script on the phone fetches it, so there's no Klue app to install on the phone.

![Klue's widgets: tank and poster, remaining quota and usage](screenshots/widgets.png)

You need [Klue Server](server.md) 0.9 or later. Without it the wizard still shows you every widget, but there's nothing for the phone to fetch from while your computer is off.

## Making one

Click the widget button at the top of a line or of a Home tab, or go to **Settings → Widgets → Make a widget**. The preview beside the options is your own lines, drawn as the phone will show them, and it changes with every choice.

1. **What it shows:** iPhone or Android, remaining quota or usage, and which lines.
2. **Look:** the style, the colors, the size and the language.
3. **Connection:** the server's address, as the phone reaches it. Klue checks that your server answers there.
4. **Your phone:** copy the script or save it as a file, and follow the steps. The page says so when your phone has fetched the widget.

Settings → Widgets lists the ones you've made and when each was last fetched. **Script** gives you a widget's script again, and **Revoke** stops it.

## What there is

**Remaining quota** shows what's left, each add-on, rollover and gift that's part of it, the line's balance and when it renews. **Usage** shows what you've used, on a chart, for today, the last 7 days, this cycle, past cycles or months.

| Style | |
| --- | --- |
| Tank | The widget fills up like a tank: the level is what's left |
| Poster | One big number, and a bar |

Each comes in **Light** and **Dark**, in Klue's colors, and **Carrier** and **Carrier, dark**, in the line's carrier's.

| Size | Where | Lines |
| --- | --- | --- |
| Small, Medium | iPhone Home Screen | 1 |
| Large | iPhone Home Screen | Up to 6 for remaining quota, 1 for usage |
| Lock Screen, round or wide | iPhone Lock Screen, in the phone's own colors | 1 |
| 2 × 2, 4 × 1, 4 × 2 | Android, in Home Screen cells | 1 |
| 4 × 3 | Android | Up to 6 for remaining quota, 1 for usage |

## On an iPhone

The script is for [Scriptable](https://scriptable.app), which is free on the App Store.

1. Get the script to the phone: send it to yourself, or, with iCloud Drive on your computer, save the file into its Scriptable folder.
2. In Scriptable, tap **+** and paste it (a file saved to iCloud Drive is already there). Run it once to see the widget.
3. If the iPhone asks to let Scriptable find devices on your local network, allow it.
4. Touch and hold the Home Screen, tap **Edit**, then **Add Widget**, and pick Scriptable in the size you want. Tap the widget while you're still editing, and choose the script.

One script works at every size: the widget takes the size you add. The script asks for a new picture every 15 minutes; iOS decides when it really happens, and can take longer.

## On Android

Scriptable itself is only for iPhone and iPad. [Scriptable for Android](https://uuoxz.github.io/Scriptable/) is a separate project by another developer, free and open source, that runs scripts written for Scriptable. It needs Android 8 or later, and installs from an APK on its website.

Paste the script into a new script there, run it once, then add the app's widget to the Home Screen at the size you picked and choose the script.

Two things to know:

- It doesn't have everything Scriptable has on the iPhone. The script uses only the basics and steps around what's missing, but if the widget doesn't show up on your phone, please [open an issue](https://github.com/karimawi/klue/issues) and say which phone it is.
- It may not accept Klue Server's own certificate. If the script says it can't reach the server while the phone's browser can, give the server a domain with a certificate phones trust, and make the script again with that link: see below.

## The server's address

The phone has to reach the server wherever it is.

- **A VPS:** its public address, with the port: `203.0.113.7:8443`.
- **A computer at home:** an address such as `192.168.1.20` works on your own Wi-Fi only. Away from home the widget keeps its last picture for 6 hours, then says it can't reach the server. A VPN on both, such as Tailscale, makes it work everywhere.
- **A domain behind a reverse proxy** (Caddy, nginx): write the whole link, `https://klue.example.com`. Widgets need `/widget.png` and nothing else from the server.

Klue Server makes its own certificate. The app checks it against the server's key, but Scriptable can't, so it's told to accept any certificate. Someone who controls the network the phone is on could then read the widget's key, and with it see that widget's lines as pictures, until you revoke it. With a domain that has a real certificate, the script leaves the phone's checks on.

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

What the link leaves out is as you chose it in the wizard, and `size` takes the iPhone's too: `small`, `medium`, `large`, `circle`, `rectangle`. `scale`, from 1 to 6, is how sharp it is: 3 if left out. Most such apps need an address with a certificate phones trust. The server's own key is refused in a link, since links end up in histories and logs.

## From a terminal

[klue-cli](cli.md#widgets) makes the same scripts:

```sh
klue-cli widgets make home --style poster --look dark -o klue-widget.js
```

## When something's wrong

| The widget says | What to do |
| --- | --- |
| Can't reach Klue Server | Open `https://<the address>/v1/ping` in the phone's browser. If that fails too, the address or the network is the problem. If it says `ok`, see the certificate note under [Android](#on-android) |
| This widget's key was revoked | Make the widget again |
| There's no line … for this key | The Parameter field names a line this widget wasn't made with |
| Klue has a round and a wide widget for the Lock Screen | The space above the clock takes text only. Add it below the clock |
