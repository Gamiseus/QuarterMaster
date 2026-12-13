import { describe, expect, it } from "vitest";
import { renderMarkdown, showLocalImages } from "../../src/lib/markdown";

describe("renderMarkdown", () => {
  it("escapes raw html and renders emphasis", () => {
    const html = renderMarkdown("<script>x</script>**b**");
    expect(html).toContain("<strong>b</strong>");
    expect(html).not.toContain("<script");
  });

  it("adds rel to links", () => {
    const html = renderMarkdown("see https://example.com");
    expect(html).toContain('rel="noopener noreferrer"');
  });

  it("shows https images with their alt text", () => {
    const html = renderMarkdown('![A "shot"](https://example.com/shot.png)');
    expect(html).toContain('<img src="https://example.com/shot.png" alt="A &quot;shot&quot;" referrerpolicy="no-referrer">');
  });

  it("shows an https badge inside its link", () => {
    const html = renderMarkdown("[![Build](https://ci.example/badge.svg)](https://ci.example)");
    expect(html).toMatch(/<a href="https:\/\/ci\.example"[^>]*><img src="https:\/\/ci\.example\/badge\.svg" alt="Build"/);
  });

  it("keeps http and data images as links", () => {
    const http = renderMarkdown("![Old](http://example.com/a.png)");
    expect(http).not.toContain("<img");
    expect(http).toContain('<a href="http://example.com/a.png"');
    expect(http).not.toContain("data-local-image");
    const data = renderMarkdown("![Inline](data:image/png;base64,AAAA)");
    expect(data).not.toContain("<img");
    expect(data).not.toContain("data-local-image");
  });

  it("marks relative images for the mod's folder and keeps their link", () => {
    const html = renderMarkdown("![Map](<docs/my map.png>) [![Logo](logo.png)](https://example.com)");
    expect(html).not.toContain("<img");
    expect(html).toContain('<a href="docs/my%20map.png" rel="noopener noreferrer" data-external="" data-local-image="docs/my%20map.png" data-alt="Map">Map</a>');
    expect(html).toContain('<span data-local-image="logo.png" data-alt="Logo">Logo</span>');
    expect(renderMarkdown("![Root](/abs.png)")).not.toContain("data-local-image");
  });

  it("escapes raw html in image alt text", () => {
    const html = renderMarkdown('![<b onload="x">](https://example.com/a.png)');
    expect(html).not.toContain("<b");
  });
});

describe("showLocalImages", () => {
  const flush = () => new Promise((r) => setTimeout(r, 0));

  it("puts the pictures the folder has in place of their link", async () => {
    const node = document.createElement("div");
    node.innerHTML = renderMarkdown("![Map](<docs/my map.png>) ![Gone](gone.png) [![Logo](logo.png)](https://example.com)");
    const asked: string[] = [];
    showLocalImages(async (path) => {
      asked.push(path);
      return path === "gone.png" ? null : "data:image/png;base64,AAAA";
    })(node);
    await flush();
    expect(asked).toEqual(["docs/my map.png", "gone.png", "logo.png"]);
    const imgs = [...node.querySelectorAll("img")];
    expect(imgs.map((i) => i.alt)).toEqual(["Map", "Logo"]);
    expect(imgs[1].parentElement?.tagName).toBe("A");
    expect(node.querySelector('a[href="gone.png"]')?.textContent).toBe("Gone");
  });

  it("ignores anything but a data image and a failed load", async () => {
    const node = document.createElement("div");
    node.innerHTML = renderMarkdown("![A](a.png) ![B](b.png)");
    showLocalImages(async (path) => {
      if (path === "b.png") throw new Error("no");
      return "https://example.com/a.png";
    })(node);
    await flush();
    expect(node.querySelector("img")).toBeNull();
    expect(node.querySelectorAll("a")).toHaveLength(2);
  });
});
