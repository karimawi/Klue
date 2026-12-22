const REPO = "karimawi/Klue";

const FILES = {
  windows: { suffix: "-windows-x64.zip", name: "Windows" },
  "mac-arm": { suffix: "-macos-arm64.dmg", name: "macOS" },
  "mac-intel": { suffix: "-macos-x64.dmg", name: "macOS" },
  deb: { suffix: "-linux-x64.deb", name: "Linux" },
  tar: { suffix: "-linux-x64.tar.gz", name: "Linux" },
};

// What the browser says it runs on. The user agent is only asked when it doesn't say: some
// Linux browsers call themselves Safari on a Mac there, to get the same pages.
function platform() {
  const ua = navigator.userAgent;
  if (/android|iphone|ipad|ipod/i.test(ua)) return null;
  for (const says of [navigator.userAgentData && navigator.userAgentData.platform, navigator.platform, ua]) {
    if (!says) continue;
    if (/linux|x11/i.test(says)) return "linux";
    if (/^win|windows/i.test(says)) return "windows";
    // An iPad says it's a Mac, but a Mac has no touch screen.
    if (/mac/i.test(says)) return navigator.maxTouchPoints > 1 ? null : "mac-arm";
  }
  return null;
}

const mine = platform();
const hero = document.querySelector("[data-hero-download]");

if (mine) {
  // Which of the Linux files depends on the distribution, which browsers don't say, so there
  // the button leads to the choice.
  hero.querySelector("span").textContent = `Download for ${mine === "linux" ? "Linux" : FILES[mine].name}`;
  document.querySelector(`.dl[data-file="${mine}"]`)?.classList.add("mine");
  if (mine === "linux") document.querySelector("[data-linux]")?.classList.add("mine");
}

document.querySelector("[data-copy]")?.addEventListener("click", async (e) => {
  const button = e.currentTarget;
  await navigator.clipboard.writeText(document.querySelector("[data-command]").textContent);
  button.textContent = "Copied";
  setTimeout(() => (button.textContent = "Copy"), 1600);
});

// Point the buttons at the newest full release's files, the one the app's updater offers too.
// A pre-release is there to be tried first; it's only used while there's no full release.
fetch(`https://api.github.com/repos/${REPO}/releases?per_page=10`, { headers: { Accept: "application/vnd.github+json" } })
  .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
  .then((releases) => {
    const usable = releases.filter((r) => !r.draft && r.assets.length);
    const release = usable.find((r) => !r.prerelease) ?? usable[0];
    if (!release) return;
    const version = `v${release.tag_name.replace(/^v/, "")}${release.prerelease ? " beta" : ""}`;
    document.querySelectorAll("[data-version]").forEach((el) => (el.textContent = version));
    for (const [key, file] of Object.entries(FILES)) {
      const asset = release.assets.find((a) => a.name.endsWith(file.suffix));
      const url = asset ? asset.browser_download_url : release.html_url;
      document.querySelectorAll(`.dl[data-file="${key}"]`).forEach((el) => (el.href = url));
      if (key === mine && asset) hero.href = url;
    }
  })
  .catch(() => {});

// Sections slide in as they come into view.
const reveal = new IntersectionObserver(
  (entries) => {
    for (const e of entries) {
      if (e.isIntersecting) {
        e.target.classList.add("in");
        reveal.unobserve(e.target);
      }
    }
  },
  { rootMargin: "0px 0px -8% 0px", threshold: 0.08 },
);
document.querySelectorAll(".reveal").forEach((el) => reveal.observe(el));

// A line under the nav once the page scrolls.
const nav = document.querySelector(".nav");
const onScroll = () => nav.classList.toggle("scrolled", window.scrollY > 8);
window.addEventListener("scroll", onScroll, { passive: true });
onScroll();

// Gallery arrows.
const gallery = document.querySelector(".gallery");
document.querySelectorAll("[data-scroll]").forEach((button) => {
  button.addEventListener("click", () => {
    const step = gallery.querySelector("figure").getBoundingClientRect().width + 28;
    gallery.scrollBy({ left: step * Number(button.dataset.scroll), behavior: "smooth" });
  });
});

document.querySelectorAll("[data-year]").forEach((el) => (el.textContent = new Date().getFullYear()));
