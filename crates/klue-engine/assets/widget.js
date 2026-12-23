// Variables used by Scriptable.
// These must be at the very top of the file. Do not edit.
// icon-color: yellow; icon-glyph: tachometer-alt;

// {{title}}
// Klue Server draws the picture; this script fetches it and shows it.
// https://github.com/karimawi/klue/blob/main/docs/widgets.md

const CONFIG = {
{{config}}
};

const TEXTS = {
  en: {
    revoked: "This widget's key was revoked. Make the widget again in Klue.",
    refused: "Klue Server couldn't draw this widget.",
    away: "Can't reach Klue Server.",
    inline: "Klue has a round and a wide widget for the Lock Screen.",
  },
  ar: {
    revoked: "تم إلغاء مفتاح هذا الويدجت. أنشئه من جديد في Klue.",
    refused: "تعذّر على Klue Server رسم هذا الويدجت.",
    away: "تعذّر الوصول إلى Klue Server.",
    inline: "لدى Klue ويدجت دائري وآخر عريض لشاشة القفل.",
  },
};

// A widget's own settings can change any choice for that widget alone. In its Parameter
// field, write for example: look=dark&by=week
const options = {
  line: CONFIG.lines.join(","),
  type: CONFIG.type,
  by: CONFIG.by,
  style: CONFIG.style,
  look: CONFIG.look,
  size: CONFIG.size,
  lang: CONFIG.language,
};
const parameter = String((typeof args !== "undefined" && args.widgetParameter) || "");
for (const part of parameter.split("&")) {
  const at = part.indexOf("=");
  if (at > 0) options[part.slice(0, at).trim()] = part.slice(at + 1).trim();
}

// An iPhone says which size the widget is. Android's sizes are the grid's, as chosen above.
const family = (typeof config !== "undefined" && config.widgetFamily) || null;
const SIZES = {
  small: "small",
  medium: "medium",
  large: "large",
  extraLarge: "medium",
  extraLargePortrait: "large",
  accessoryCircular: "circle",
  accessoryRectangular: "rectangle",
};
const onAndroid = /^\d/.test(options.size);
if (!onAndroid && SIZES[family]) options.size = SIZES[family];
const onLockScreen = options.size === "circle" || options.size === "rectangle";
const texts = TEXTS[options.lang] || TEXTS.en;

function pictureUrl() {
  const sharpness = family === "extraLarge" ? 6 : 3;
  const query = Object.entries({ ...options, scale: sharpness })
    .filter(([, value]) => value !== undefined && value !== "")
    .map(([name, value]) => `${encodeURIComponent(name)}=${encodeURIComponent(value)}`);
  return `${CONFIG.server}/widget.png?${query.join("&")}`;
}

function request() {
  const r = new Request(pictureUrl());
  r.headers = { Authorization: `Bearer ${CONFIG.key}` };
  r.timeoutInterval = 20;
  // Klue Server makes its own certificate, which no phone knows.
  if (CONFIG.ownCertificate) r.allowInsecureRequest = true;
  return r;
}

// The last picture is kept, for when the server can't be reached.
const kept = {
  path(ending) {
    const files = FileManager.local();
    const name = `klue ${Script.name()} ${options.size} ${parameter}`.replace(/[^\p{L}\p{N}]+/gu, "-");
    return files.joinPath(files.libraryDirectory(), name + ending);
  },
  save(image) {
    try {
      const files = FileManager.local();
      files.writeImage(this.path(".png"), image);
      files.writeString(this.path(".txt"), String(Date.now()));
    } catch (e) {
      console.log(`The picture wasn't kept: ${e}`);
    }
  },
  read() {
    try {
      const files = FileManager.local();
      const age = Date.now() - Number(files.readString(this.path(".txt")));
      return age < CONFIG.keepHours * 3600000 ? files.readImage(this.path(".png")) : null;
    } catch (e) {
      return null;
    }
  },
};

// A picture, or what to say instead.
async function fetchPicture() {
  const asked = request();
  try {
    const image = await asked.loadImage();
    if (image && statusOf(asked) < 400) {
      kept.save(image);
      return { image };
    }
  } catch (e) {
    console.log(`No picture: ${e}`);
  }
  const status = statusOf(asked);
  if (status === 401) return { says: texts.revoked };
  if (status >= 400 && status < 500) {
    // The server says what's wrong with what was asked for.
    let why = "";
    try {
      why = await request().loadString();
    } catch (e) {}
    return { says: why && why.length < 200 ? why : texts.refused };
  }
  const image = kept.read();
  return image ? { image } : { says: texts.away };
}

function statusOf(asked) {
  return Number((asked.response && asked.response.statusCode) || 0);
}

function makeWidget({ image, says }) {
  const widget = new ListWidget();
  widget.refreshAfterDate = new Date(Date.now() + CONFIG.refreshMinutes * 60000);
  if (!image) {
    const text = widget.addText(says);
    text.font = Font.mediumSystemFont(onLockScreen ? 11 : 13);
    text.minimumScaleFactor = 0.6;
  } else if (onLockScreen) {
    // The Lock Screen tints what's drawn, and shows no background.
    widget.setPadding(0, 0, 0, 0);
    widget.addImage(image).resizable = true;
  } else {
    widget.setPadding(0, 0, 0, 0);
    widget.backgroundImage = image;
  }
  return widget;
}

const widget = makeWidget(family === "accessoryInline" ? { says: texts.inline } : await fetchPicture());
if (typeof config === "undefined" || config.runsInWidget || onAndroid) Script.setWidget(widget);
if (typeof config === "undefined" || !config.runsInWidget) {
  // Run in the app: a preview.
  const previews = {
    small: "presentSmall",
    large: "presentLarge",
    "4x3": "presentLarge",
    "2x2": "presentSmall",
    circle: "presentAccessoryCircular",
    rectangle: "presentAccessoryRectangular",
  };
  const present = previews[options.size] || "presentMedium";
  if (typeof widget[present] === "function") await widget[present]();
}
Script.complete();
