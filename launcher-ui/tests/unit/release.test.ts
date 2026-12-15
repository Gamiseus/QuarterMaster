import { describe, expect, it } from "vitest";
import { changelogLines, publishSnippet, registryText, releasePageUrl } from "../../src/lib/engine/release";
import { isProblemLine, linkOf } from "../../src/lib/engine/testlog";

describe("test run log links", () => {
  const files = ["includes/radio.lua", "main.lua", "README.md"];

  it("links a line that names a file of the mod, by the end of its path", () => {
    const text = "Error: Mods/field_radio/includes/radio.lua:4: attempt to call a nil value";
    const link = linkOf(text, files);
    expect(link).toMatchObject({ path: "includes/radio.lua", line: 4, start: 7 });
    expect(text.slice(link!.start, link!.end)).toBe("Mods/field_radio/includes/radio.lua:4");
    expect(linkOf("Mods\\field_radio\\main.lua:12: boom", files)?.path).toBe("main.lua");
  });

  it("leaves the game's own files and other mods' files alone", () => {
    expect(linkOf("Error: scripts/ui/hud.lua:41: attempt to index a nil value", files)).toBeNull();
    expect(linkOf("Error: Mods/other/includes/radio2.lua:4: x", files)).toBeNull();
  });

  it("links a module patch's chunk name to the mod's file", () => {
    const modules = new Map([["includes/radio", "includes/radio.lua"]]);
    expect(linkOf('[string "includes/radio"]:9: bad argument', files, modules)).toMatchObject({ path: "includes/radio.lua", line: 9 });
  });

  it("picks out errors and warnings", () => {
    expect(isProblemLine("[error] boom")).toBe(true);
    expect(isProblemLine("stack traceback:")).toBe(true);
    expect(isProblemLine("[QM] Loading Field Radio")).toBe(false);
  });
});

describe("release helpers", () => {
  it("fills GitHub's new release page", () => {
    const url = new URL(releasePageUrl("you/radio", "1.1.0", "Field Radio", ["Longer range", "Fix"]));
    expect(url.origin + url.pathname).toBe("https://github.com/you/radio/releases/new");
    expect(url.searchParams.get("tag")).toBe("v1.1.0");
    expect(url.searchParams.get("title")).toBe("Field Radio 1.1.0");
    expect(url.searchParams.get("body")).toBe("- Longer range\n- Fix");
  });

  it("writes the listing texts", () => {
    expect(publishSnippet("you/radio", "Radio.zip")).toBe('[publish]\nrepository = "you/radio"\nasset = "Radio.zip"\nsummary = "One line shown in the mod list."\n');
    expect(registryText("you/radio")).toEqual({ file: "registry/you.toml", text: 'repository = "you/radio"\n' });
    expect(registryText("").file).toBe("registry/your-name.toml");
  });

  it("reads changelog lines from a text box", () => {
    expect(changelogLines("- Longer range\n\n* Fixed\n  plain  \n")).toEqual(["Longer range", "Fixed", "plain"]);
  });
});
