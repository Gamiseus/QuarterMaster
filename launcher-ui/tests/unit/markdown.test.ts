import { describe, expect, it } from "vitest";
import { renderMarkdown } from "../../src/lib/markdown";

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

  it("keeps http and data images as links", () => {
    const http = renderMarkdown("![Old](http://example.com/a.png)");
    expect(http).not.toContain("<img");
    expect(http).toContain('<a href="http://example.com/a.png"');
    expect(http).not.toContain("data-local-image");
    const data = renderMarkdown("![Inline](data:image/png;base64,AAAA)");
    expect(data).not.toContain("<img");
    expect(data).not.toContain("data-local-image");
  });

  it("escapes raw html in image alt text", () => {
    const html = renderMarkdown('![<b onload="x">](https://example.com/a.png)');
    expect(html).not.toContain("<b");
  });
});

