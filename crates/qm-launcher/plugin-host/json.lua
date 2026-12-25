local J = { null = setmetatable({}, { __tostring = function() return "null" end }) }

local ESCAPES = { ['"'] = '\\"', ["\\"] = "\\\\", ["\n"] = "\\n", ["\r"] = "\\r", ["\t"] = "\\t" }
local function text(s) return '"' .. s:gsub('[%c"\\]', function(c) return ESCAPES[c] or ("\\u%04x"):format(c:byte()) end) .. '"' end

-- A table with something at 1 is a list, and so is one that says it is: setmetatable({}, json.list).
J.list = {}
function J.encode(v)
  local kind = type(v)
  if kind == "string" then return text(v) end
  if kind == "number" then return (v ~= v or v == math.huge or v == -math.huge) and "null" or ("%.14g"):format(v) end
  if kind == "boolean" then return tostring(v) end
  if kind ~= "table" or v == J.null then return "null" end
  local out = {}
  if v[1] ~= nil or getmetatable(v) == J.list then
    for i = 1, #v do out[i] = J.encode(v[i]) end
    return "[" .. table.concat(out, ",") .. "]"
  end
  for k, x in pairs(v) do if type(k) == "string" and type(x) ~= "function" then out[#out + 1] = text(k) .. ":" .. J.encode(x) end end
  table.sort(out)
  return "{" .. table.concat(out, ",") .. "}"
end

local function utf8(n)
  if n < 0x80 then return string.char(n) end
  if n < 0x800 then return string.char(0xC0 + math.floor(n / 0x40), 0x80 + n % 0x40) end
  if n < 0x10000 then return string.char(0xE0 + math.floor(n / 0x1000), 0x80 + math.floor(n / 0x40) % 0x40, 0x80 + n % 0x40) end
  return string.char(0xF0 + math.floor(n / 0x40000), 0x80 + math.floor(n / 0x1000) % 0x40, 0x80 + math.floor(n / 0x40) % 0x40, 0x80 + n % 0x40)
end
local PLAIN = { b = "\b", f = "\f", n = "\n", r = "\r", t = "\t", ['"'] = '"', ["\\"] = "\\", ["/"] = "/" }

function J.decode(s)
  local at = 1
  local value
  local function skip() at = s:find("[^ \t\r\n]", at) or #s + 1 end
  local function str()
    local out = {}
    at = at + 1
    while true do
      local stop = s:find('["\\]', at) or error("a text has no end")
      out[#out + 1] = s:sub(at, stop - 1)
      if s:byte(stop) == 34 then at = stop + 1 return table.concat(out) end
      local c = s:sub(stop + 1, stop + 1)
      if c == "u" then
        local n = tonumber(s:sub(stop + 2, stop + 5), 16) or error("a letter can't be read")
        at = stop + 6
        if n >= 0xD800 and n < 0xDC00 and s:sub(at, at + 1) == "\\u" then
          n = 0x10000 + (n - 0xD800) * 0x400 + (tonumber(s:sub(at + 2, at + 5), 16) or 0xDC00) - 0xDC00
          at = at + 6
        end
        out[#out + 1] = utf8(n)
      else out[#out + 1], at = PLAIN[c] or error("a letter can't be read"), stop + 2 end
    end
  end
  function value()
    skip()
    local c = s:sub(at, at)
    if c == '"' then return str() end
    if c == "{" or c == "[" then
      local out, close = c == "[" and setmetatable({}, J.list) or {}, c == "[" and "]" or "}"
      at = at + 1
      skip()
      if s:sub(at, at) == close then at = at + 1 return out end
      while true do
        local key
        if c == "{" then skip() key = str() skip() at = at + 1 end
        local v = value()
        if c == "{" then out[key] = v else out[#out + 1] = v end
        skip()
        local after = s:sub(at, at)
        at = at + 1
        if after == close then return out elseif after ~= "," then error("a table has no end") end
      end
    end
    for word, v in pairs({ ["true"] = true, ["false"] = false }) do if s:sub(at, at + #word - 1) == word then at = at + #word return v end end
    if s:sub(at, at + 3) == "null" then at = at + 4 return nil end
    local number = s:match("^-?[%d.]+[eE]?[+-]?%d*", at) or error("not JSON")
    at = at + #number
    return tonumber(number)
  end
  return value()
end

return J
