const root = document.documentElement;
const calm = matchMedia("(prefers-reduced-motion: reduce)");

/* The themes: the page wears the one that is picked, from the picked logo outwards. */

const themes = document.querySelector(".themes");
const themeInputs = [...themes.elements.theme];
const themeName = themes.querySelector(".theme-name");

function showPicked() {
  const picked = themeInputs.find((input) => input.value === root.dataset.theme) ?? themeInputs[0];
  root.dataset.theme = picked.value;
  picked.checked = true;
  themeName.textContent = picked.getAttribute("aria-label");
}
showPicked();

themes.addEventListener("change", async ({ target }) => {
  const wear = () => {
    root.dataset.theme = themeInputs.find((input) => input.checked).value;
    showPicked();
  };
  try {
    localStorage.setItem("kanso-site-theme", target.value);
  } catch {
    // No storage: the choice lasts as long as the page
  }

  // The letters of the new theme first, or the page would jump once they arrive
  const style = getComputedStyle(target.parentElement);
  const fonts = ["--font-heading", "--font-body"].map((name) =>
    document.fonts.load(`600 20px ${style.getPropertyValue(name)}`).catch(() => {})
  );
  await Promise.race([Promise.all(fonts), new Promise((done) => setTimeout(done, 600))]);

  if (!document.startViewTransition || calm.matches) return wear();
  const box = target.parentElement.getBoundingClientRect();
  const x = box.left + box.width / 2;
  const y = box.top + box.height / 2;
  const reach = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  const change = document.startViewTransition(wear);
  change.ready
    .then(() =>
      root.animate(
        { clipPath: [`circle(0 at ${x}px ${y}px)`, `circle(${reach}px at ${x}px ${y}px)`] },
        { duration: 520, easing: "cubic-bezier(0.3, 0.7, 0.2, 1)", pseudoElement: "::view-transition-new(root)" }
      )
    )
    .catch(() => {});
});

/* The small library: its side panel filters it by store, as in Kanso. */

const side = document.querySelector(".kanso-side");
const covers = [...document.querySelectorAll(".kanso-grid li")];
side.addEventListener("click", (event) => {
  const pressed = event.target.closest("button");
  if (!pressed) return;
  for (const button of side.querySelectorAll("button")) button.setAttribute("aria-pressed", String(button === pressed));
  for (const cover of covers) cover.hidden = pressed.dataset.store !== "" && cover.dataset.store !== pressed.dataset.store;
});

/* The other language opens at the same point of the page. */

for (const link of document.querySelectorAll("[data-language]")) {
  link.addEventListener("click", () => {
    const seen = [...document.querySelectorAll("main > section[id]")].filter(
      (section) => section.getBoundingClientRect().top < innerHeight / 2
    );
    link.hash = seen.length ? seen.at(-1).id : "";
  });
}

/* The downloads: straight to the file of the latest release. If GitHub does not answer, the
   buttons stay what they are without this script, links to the page of the releases. */

const FILES = { windows: /_x64-setup\.exe$/, mac: /_universal\.dmg$/ };
const API = "https://api.github.com/repos/SpheralComa441/Kanso/releases";

const isMac = /mac/i.test(navigator.userAgentData?.platform ?? navigator.platform) && navigator.maxTouchPoints < 2;
root.dataset.system = isMac ? "mac" : "windows";

async function ask(address) {
  const answer = await fetch(address, { headers: { Accept: "application/vnd.github+json" } });
  if (!answer.ok) throw new Error(`GitHub answered ${answer.status}`);
  return answer.json();
}

function offer(release, system) {
  const file = release.assets.find(({ name }) => FILES[system].test(name));
  if (!file) return false;
  for (const link of document.querySelectorAll(`[data-download="${system}"]`)) {
    link.href = file.browser_download_url;
    link.dataset.direct = "";
  }
  const size = Math.round(file.size / 1e6);
  document.querySelector(`[data-release="${system}"]`).textContent = `. Kanso ${release.tag_name.replace(/^v/, "")}, ${size} MB`;
  return true;
}

try {
  const latest = await ask(`${API}/latest`);
  const missing = Object.keys(FILES).filter((system) => !offer(latest, system));
  if (missing.length) {
    // A release can be for one system alone: the other has its file in an earlier one
    const earlier = (await ask(`${API}?per_page=20`)).filter(({ draft, prerelease }) => !draft && !prerelease);
    for (const system of missing) earlier.some((release) => offer(release, system));
  }
} catch (error) {
  console.info("Kanso: the latest release could not be read.", error);
}

// Once a download has begun, what to do with the file is what one looks for next
for (const link of document.querySelectorAll("[data-then]")) {
  link.addEventListener("click", () => {
    if (!("direct" in link.dataset)) return;
    setTimeout(() => document.querySelector(link.dataset.then).scrollIntoView({ behavior: calm.matches ? "auto" : "smooth" }), 400);
  });
}
