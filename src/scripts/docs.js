if (!matchMedia("(prefers-reduced-motion: reduce)").matches) document.documentElement.classList.add("motion");

document.querySelectorAll("table").forEach((table) => {
  const box = document.createElement("div");
  box.className = "tbl";
  table.replaceWith(box);
  box.append(table);
});

document.querySelectorAll("pre").forEach((pre) => {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "copy";
  button.textContent = "Copy";
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(pre.querySelector("code").textContent);
      button.textContent = "Copied";
    } catch {
      button.textContent = "Select it";
    }
    setTimeout(() => { button.textContent = "Copy"; }, 1600);
  });
  pre.append(button);
});

// Installer links (data-asset is the end of the file name) point at the latest
// release's files. They stay on the release page if GitHub doesn't answer.
const assetLinks = document.querySelectorAll("a[data-asset]");
if (assetLinks.length) {
  fetch("https://api.github.com/repos/chteau/rbx-native/releases/latest")
    .then((r) => (r.ok ? r.json() : null))
    .then((release) => {
      if (!release) return;
      assetLinks.forEach((a) => {
        const asset = release.assets.find((x) => x.name.endsWith(a.dataset.asset));
        if (asset) a.href = asset.browser_download_url;
      });
    })
    .catch(() => {});
}
