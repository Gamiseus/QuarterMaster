-- The program a plugin of QM Engine runs in. Its window starts far off the screen; QuarterMaster
-- then puts it into its own.
local ok, ffi = pcall(require, "ffi")
if ok and ffi.os == "Windows" then
  -- pixels are pixels, as in the window it goes into
  pcall(function()
    ffi.cdef("int SetProcessDpiAwarenessContext(void *);")
    ffi.C.SetProcessDpiAwarenessContext(ffi.cast("void *", -4))
  end)
end

function love.conf(t)
  t.identity = "plugins"
  t.version = "11.5"
  t.window.title = "QM Engine plugin"
  t.window.width, t.window.height = 640, 480
  t.window.minwidth, t.window.minheight = 1, 1
  t.window.x, t.window.y = -8000, -8000
  -- with a border here, which QuarterMaster takes off: one made without can't be sized from outside
  t.window.resizable = true
  t.modules.joystick, t.modules.touch, t.modules.video, t.modules.physics = false, false, false, false
end
