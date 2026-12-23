//! `sharp_window.lua` and `window_mode.lua` on the game's LuaJIT, over a stand-in for LÖVE.
use super::{SHARP_WINDOW_LUA, WINDOW_MODE_LUA};
use qm_core::compile::LuaCompiler;

fn run(test: &str) {
    run_with(SHARP_WINDOW_LUA, test);
}

fn run_with(script: &str, test: &str) {
    let Some(c) =
        LuaCompiler::find(&qm_schema::dev_game!()).and_then(|p| LuaCompiler::load(&p).ok())
    else {
        eprintln!("lua51.dll not found; skipped");
        return;
    };
    let chunk = format!(
        "SCRIPT = [==[\n{script}]==]\n{}\n{test}\nreturn \"ok\"",
        include_str!("../testdata/sharp_window_harness.lua")
    );
    assert_eq!(c.run_chunk("sharp_window", &chunk), Ok(Some("ok".into())));
}

#[test]
fn a_frame_is_drawn_for_1280_by_720_and_shown_over_the_window() {
    run(r#"
start(1920, 1200)
local g = love.graphics
local w, h = g.getDimensions() eq(w .. "x" .. h, "1280x720", "what the game draws for")
eq(g.getWidth() .. "x" .. g.getHeight(), "1280x720", "one by one")
eq(g.getPixelWidth() .. "x" .. g.getPixelHeight(), "1920x1080", "its pixels")
local canvas
frame(function()
  canvas = W.active
  eq(canvas.dpi, 1.5, "drawn onto a canvas with the window's pixels")
  eq(g.getCanvas(), nil, "which no mod sees")
  g.setCanvas(g.newCanvas(300, 200)) eq(W.active.dpi, 1, "a mod's own canvas is as it was asked for")
  g.setCanvas() eq(W.active, canvas, "and gives way to the game's")
  g.reset() eq(W.active, canvas, "so does a reset")
end)
eq(W.active, nil, "nothing is left on")
local s = W.shown[1]
eq(s.what, canvas, "the canvas is shown") eq(s.on, nil, "on the window")
eq(s.x .. "," .. s.y .. "," .. s.sx, "0,60,1.5", "with bars above and below")
eq(g.newCanvas().dpi, 1.5, "a canvas for the whole screen gets its pixels")
eq(g.newCanvas(1280, 720).dpi, 1.5, "asked for by its size too")
"#);
}

/// Mazocore's ground is strips 32 wide, each cut to whole pixels.
#[test]
fn a_strip_of_the_map_is_a_whole_number_of_pixels() {
    run(r#"
for _, size in ipairs({ { 1366, 768 }, { 1360, 768 }, { 1920, 1080 }, { 2560, 1440 }, { 1700, 1000 }, { 3840, 2160 } }) do
  start(size[1], size[2])
  frame(function() local s = W.active.dpi * 32 eq(s % 1, 0, "at " .. size[1]) assert(W.active.dpi * 1280 >= size[1] * 0.99 or W.active.dpi * 720 >= size[2]) end)
end
start(1000, 600) frame(function() eq(W.active.dpi, 1, "never fewer pixels than the game's") end)
"#);
}

#[test]
fn the_mouse_is_turned_into_the_games_units() {
    run(r#"
start(1920, 1200)
local m, h = love.mouse, love.handlers
W.mouse = { 960, 600 }
local x, y = m.getPosition() eq(x .. "," .. y, "640,360", "the middle")
eq(m.getX() .. "," .. m.getY(), "640,360", "one by one")
h.mousepressed(960, 600, 1, false) eq(got[2] .. "," .. got[3] .. "," .. got[4], "640,360,1", "a click")
h.mousereleased(0, 60, 2) eq(got[2] .. "," .. got[3], "0,0", "the picture's corner")
h.mousemoved(960, 600, 15, 30) eq(got[4] .. "," .. got[5], "10,20", "a move")
m.setPosition(0, 0) eq(W.mouse[1] .. "," .. W.mouse[2], "0,60", "put there")
m.setX(1280) eq(W.mouse[1] .. "," .. W.mouse[2], "1920,60", "sideways") m.setY(720) eq(W.mouse[2], 1140, "down")
"#);
}

/// The game sets 1280 by 720 as it loads and when its frame is shown or hidden.
#[test]
fn the_picked_size_holds_in_and_out_of_full_screen() {
    run(r#"
start(1600, 900, { vsync = 0, resizable = true })
local win = love.window
win.setMode(1280, 720, { resizable = false, vsync = true, borderless = true })
eq(W.w .. "x" .. W.h, "1600x900", "the size picked") eq(W.flags.vsync, 0, "VSync too") eq(W.flags.resizable, true, "and resizable, though a window without a frame never says so")
local w, h = win.getMode() eq(w .. "x" .. h, "1280x720", "what the game is told")
win.setFullscreen(true, "exclusive")
eq(W.flags.fullscreentype, "desktop", "the monitor keeps its mode")
love.handlers.resize(2560, 1440)
frame(function() eq(W.active.dpi, 2, "the monitor's pixels") win.setFullscreen(false) eq(W.active.dpi, 1.25, "left while drawing") end)
eq(W.w .. "x" .. W.h, "1600x900", "out of it again")
win.updateMode(1280, 720, { display = 2 })
eq(W.flags.borderless, true, "updateMode keeps what it isn't told") eq(W.flags.display, 2, "and sets the rest")
-- Started in full screen, the window's size is only in conf.lua.
start(1600, 900, { fullscreen = true })
love.window.setMode(1280, 720, { borderless = true })
eq(W.w .. "x" .. W.h, "1600x900", "after a start in full screen")
"#);
}

#[test]
fn a_mod_that_sets_another_size_turns_it_off() {
    run(r#"
start(1920, 1080)
frame(function() love.window.setMode(2000, 800, {}) eq(W.active, nil, "no canvas") end)
eq(love.graphics.getWidth() .. "x" .. love.graphics.getHeight(), "2000x800", "the window as it is")
W.mouse = { 1500, 700 } eq(love.mouse.getX(), 1500, "and the mouse")
love.handlers.resize(1000, 500) eq(got[1] .. got[2], "resize1000", "it hears of a new size")
frame(function() eq(W.active, nil, "drawn straight onto the window") end)
"#);
}

#[test]
fn fonts_get_the_monitors_pixels_at_the_same_size() {
    run(r#"
start(1280, 720)
local f = love.graphics.newFont
eq(f("a.ttf", 20).dpi, 2, "a file") eq(f("a.ttf", 20).size, 20, "its size") eq(f(14).dpi, 2, "a size") eq(f().size, 12, "neither")
eq(f("a.ttf").dpi, 2, "a file without a size") eq(f("a.ttf", 20, "mono", 1).dpi, 1, "a mod's own scale")
eq(f("a.fnt").from, "a.fnt", "a font of images")
"#);
}

/// What a mod may do that LÖVE allows, and that a canvas in the way or a name looked up again would break.
#[test]
fn mods_can_wrap_and_clear_as_in_the_game_alone() {
    run(r#"
start(1920, 1080)
local g, m = love.graphics, love.mouse
g.clear() love.event.pump() eq(W.active, nil, "a clear while the game loads")
m.getPosition = function() return m.getX(), m.getY() end m.getPosition()
g.getDimensions = function() return g.getWidth(), g.getHeight() end g.getDimensions()
g.getPixelDimensions = function() return g.getPixelWidth(), g.getPixelHeight() end g.getPixelDimensions()
"#);
}

#[test]
fn vsync_and_the_monitor_hold_without_sharp_picture() {
    run_with(
        WINDOW_MODE_LUA,
        r#"
start(1280, 720, { vsync = 0, display = 2 })
love.window.setMode(1280, 720, { resizable = false, vsync = true, borderless = true })
eq(W.flags.vsync, 0, "VSync") eq(W.flags.display, 2, "the monitor")
eq(W.flags.borderless, true, "the rest is the game's") eq(W.w .. "x" .. W.h, "1280x720", "the size too")
"#,
    );
}
