(() => {
  const KEY = "/.__palette";

  function palette() {
    const form = document.querySelector("form[data-md-component=palette]");
    if (!form) return;
    const inputs = [...form.querySelectorAll("input")];
    const show = (index) => {
      inputs.forEach((input, i) => {
        input.checked = i === index;
        input.nextElementSibling.hidden = i !== index;
      });
    };
    const apply = (index, store) => {
      const input = inputs[index];
      const media = input.dataset.mdColorMedia;
      let scheme = input.dataset.mdColorScheme;
      if (media === "(prefers-color-scheme)") {
        scheme = matchMedia("(prefers-color-scheme: light)").matches ? "default" : "slate";
      }
      document.body.setAttribute("data-md-color-scheme", scheme);
      show(index);
      if (store) {
        const color = { media, scheme: input.dataset.mdColorScheme, primary: "indigo", accent: "indigo" };
        try {
          localStorage.setItem(KEY, JSON.stringify({ index, color }));
        } catch (e) {}
      }
    };
    const start = Number(document.body.dataset.fcPalette) || 0;
    apply(start < inputs.length ? start : 0, false);
    inputs.forEach((input, i) => input.addEventListener("change", () => apply(i, true)));
    matchMedia("(prefers-color-scheme: light)").addEventListener("change", () => {
      const i = inputs.findIndex((input) => input.checked);
      if (inputs[i].dataset.mdColorMedia === "(prefers-color-scheme)") apply(i, false);
    });
  }

  // Each kind of file a release carries, in the order listed. FundaCAD 1 names them FundaCAD-windows-x64-setup.exe and
  // FundaCAD 2 fundacad-2-experimental-windows-x64-setup.exe, the patterns take both. The first match for the visitor's
  // system that is not for ARM goes on the big button. Signatures, updater bundles and plugins are not for download by hand.
  const KINDS = [
    { os: "windows", test: /windows.*setup\.exe$/i, label: "Installer (.exe)" },
    { os: "windows", test: /windows.*\.msi$/i, label: "MSI package" },
    { os: "windows", test: /windows.*portable\.exe$/i, label: "Portable, no install (.exe)" },
    { os: "windows", test: /windows.*\.zip$/i, label: "Zip, unpack and run" },
    { os: "macos", test: /macos.*\.dmg$/i, label: "Disk image for Apple silicon (.dmg)" },
    { os: "linux", test: /\.AppImage$/i, label: "AppImage" },
    { os: "linux", test: /\.flatpak$/i, label: "Flatpak" },
    { os: "linux", test: /\.deb$/i, label: "Debian and Ubuntu (.deb)" },
    { os: "linux", test: /\.rpm$/i, label: "Fedora and openSUSE (.rpm)" },
    { os: "linux", test: /linux.*\.tar\.gz$/i, label: "Archive, unpack and run (.tar.gz)" },
    { os: "android", test: /android.*\.apk$/i, label: "Android 10 or later, 64 bit ARM (.apk)" },
  ];
  const OS_NAMES = { windows: "Windows", macos: "macOS", linux: "Linux", android: "Android" };
  const ONE_CPU = ["macos", "android"];
  const ARM = /arm64|aarch64/i;

  function visitorOs() {
    const ua = navigator.userAgent;
    const platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || "";
    if (/android/i.test(ua)) return "android";
    if (/iphone|ipad|ipod/i.test(ua) || (navigator.userAgentData && navigator.userAgentData.mobile)) return null;
    if (/win/i.test(platform) || /windows/i.test(ua)) return "windows";
    if (/mac/i.test(platform) || /mac os x/i.test(ua)) return navigator.maxTouchPoints > 1 ? null : "macos";
    if (/linux/i.test(platform) || /linux/i.test(ua)) return "linux";
    return null;
  }

  const megabytes = (bytes) => `${Math.round(bytes / 1048576)} MB`;
  const esc = (text) => String(text).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

  function render(box, release, { early, primary }) {
    const files = [];
    for (const asset of release.assets || []) {
      const kind = KINDS.find((k) => k.test.test(asset.name));
      if (!kind) continue;
      const arm = ARM.test(asset.name) && !ONE_CPU.includes(kind.os);
      const label = arm ? `${kind.label}, for ARM` : kind.label;
      const rank = KINDS.indexOf(kind) + (arm ? KINDS.length : 0);
      files.push({ ...kind, label, arm, rank, name: asset.name, url: asset.browser_download_url, size: asset.size, updated: asset.updated_at });
    }
    files.sort((a, b) => a.rank - b.rank);
    // The development release is published once and its files are replaced by every build.
    const built = files.map((f) => f.updated).sort().pop();
    const when = new Date((early && built) || release.published_at).toLocaleDateString("en-US", { day: "numeric", month: "long", year: "numeric" });
    const meta = document.createElement("p");
    meta.className = "fc-release-meta";
    meta.innerHTML = `${early ? "Built" : "Released"} ${esc(when)}. <a href="${esc(release.html_url)}">Release notes</a>`;
    const status = box.querySelector(".fc-release-status");
    const body = document.createElement("div");
    if (!files.length) {
      body.innerHTML = `<p>This release has no installers attached. Look on the <a href="${esc(release.html_url)}">release page</a>.</p>`;
    } else {
      const os = visitorOs();
      const main = files.find((f) => f.os === os && !f.arm);
      const button = primary ? "fc-btn-primary" : "fc-btn-ghost";
      const pick = main
        ? `<a class="fc-btn ${button} fc-btn-big" href="${esc(main.url)}">Download for ${OS_NAMES[main.os]}</a>
           <p class="fc-file">${esc(main.name)}, ${megabytes(main.size)}</p>`
        : `<p>FundaCAD runs on Windows, macOS and Linux computers. Pick the file for yours.</p>`;
      const groups = Object.keys(OS_NAMES)
        .map((key) => {
          const rows = files.filter((f) => f.os === key && f !== main);
          if (!rows.length) return "";
          const items = rows.map((f) => `<li><a href="${esc(f.url)}">${esc(f.label)}</a><span>${megabytes(f.size)}</span></li>`).join("");
          return `<h3>${OS_NAMES[key]}</h3><ul>${items}</ul>`;
        })
        .join("");
      body.innerHTML = `${pick}<details class="fc-others"><summary>Other downloads</summary>${groups}</details>`;
    }
    status.replaceWith(meta, body);
  }

  function lookUp(box, repo) {
    const tag = box.dataset.fcTag;
    const early = box.hasAttribute("data-fc-early");
    const page = `https://github.com/${repo}/releases/tag/${tag}`;
    const status = box.querySelector(".fc-release-status");
    status.textContent = "Looking up the files on GitHub.";
    fetch(`https://api.github.com/repos/${repo}/releases/tags/${encodeURIComponent(tag)}`, { headers: { Accept: "application/vnd.github+json" } })
      .then((response) => {
        if (response.status === 404) return null;
        if (!response.ok) throw new Error(String(response.status));
        return response.json();
      })
      .then((release) => {
        if (release) render(box, release, { early });
        else status.innerHTML = `This release is not on GitHub right now. Look on the <a href="https://github.com/${esc(repo)}/releases">releases page</a>.`;
      })
      .catch(() => {
        status.innerHTML = `GitHub did not answer, so the files cannot be listed here. They are all on the <a href="${esc(page)}">release page</a>.`;
      });
  }

  // A finished version sorts above its own candidates, so a candidate is only offered until that version is out.
  function newestCandidate(releases) {
    const versions = releases
      .filter((release) => !release.draft)
      .map((release) => {
        const m = /^v(2)\.(\d+)\.(\d+)(?:-rc\.(\d+))?$/.exec(release.tag_name);
        return m && { release, parts: [+m[1], +m[2], +m[3], m[4] ? +m[4] : Infinity] };
      })
      .filter(Boolean)
      .sort((a, b) => b.parts.reduce((order, part, i) => order || part - a.parts[i] || 0, 0));
    const newest = versions[0];
    return newest && newest.parts[3] !== Infinity ? newest.release : null;
  }

  function offerCandidate(box, repo) {
    fetch(`https://api.github.com/repos/${repo}/releases?per_page=100`, { headers: { Accept: "application/vnd.github+json" } })
      .then((response) => (response.ok ? response.json() : []))
      .then((releases) => {
        const release = newestCandidate(releases);
        if (!release) return;
        box.querySelector("h2").textContent = `FundaCAD ${release.tag_name.slice(1)}`;
        render(box, release, { early: false, primary: true });
        box.hidden = false;
      })
      .catch(() => {});
  }

  function download() {
    const page = document.querySelector(".fc-download");
    if (!page) return;
    for (const box of page.querySelectorAll(".fc-release[data-fc-tag]")) lookUp(box, page.dataset.fcRepo);
    const candidate = page.querySelector("[data-fc-candidate]");
    if (candidate) offerCandidate(candidate, page.dataset.fcRepo);
  }

  // Two .fc-compare-side blocks, each a label and a picture, are stacked with a range input that says how much of the
  // left one shows. Without this they stay one above the other.
  function compare() {
    for (const figure of document.querySelectorAll(".fc-compare")) {
      const sides = [...figure.querySelectorAll(".fc-compare-side")];
      if (sides.length !== 2) continue;
      const [left, right] = sides.map((side) => side.querySelector(".fc-compare-label").textContent.trim());
      const range = document.createElement("input");
      range.type = "range";
      range.className = "fc-compare-range";
      range.min = 0;
      range.max = 100;
      range.step = "any";
      range.value = figure.dataset.fcAt || 50;
      range.setAttribute("aria-label", `How much of ${left} shows over ${right}`);
      const handle = document.createElement("span");
      handle.className = "fc-compare-handle";
      handle.setAttribute("aria-hidden", "true");
      const show = () => {
        const at = Number(range.value);
        figure.style.setProperty("--at", `${at}%`);
        range.setAttribute("aria-valuetext", `${Math.round(at)}% ${left}, ${100 - Math.round(at)}% ${right}`);
      };
      range.addEventListener("input", show);
      sides[1].after(range, handle);
      show();
      figure.classList.add("fc-compare-on");
    }
  }

  palette();
  download();
  compare();
  requestAnimationFrame(() => requestAnimationFrame(() => document.body.classList.add("fc-ready")));
})();
