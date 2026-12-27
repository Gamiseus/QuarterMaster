-- Hands over what QuarterMaster writes, line by line. The end of it is the end of the program.
require("love.event")
local lines = love.thread.getChannel("qm lines")
for line in io.stdin:lines() do lines:push(line) end
lines:push(false)
