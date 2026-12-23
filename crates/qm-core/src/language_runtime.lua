-- QuarterMaster: the game in the player's language.
--
-- The DLL runs this chunk just before main.lua (`language.rs`) with the pack as arguments:
--   packed   the pack's entries, checked by the DLL, as length-prefixed strings ("<bytes>:<text>")
--   modded   whether mods are loaded; only then is there a QM.Language
--   ...      the pack's fonts, as the bytes of their files
-- What a pack holds is only ever compared with and shown as text. None of it is compiled, used
-- as a pattern or put into a variable of the game.
--
-- A text is matched whole where it is drawn: against the entries, then against the templates
-- ("{1} picked up by {2}"), then line by line, then sentence by sentence. What has no
-- translation is drawn as it is, in English.
local packed, modded = ...
local font_files = { select(3, ...) }

local find, sub, gsub, byte, upper, lower = string.find, string.sub, string.gsub, string.byte, string.upper, string.lower
local match, gmatch, concat = string.match, string.gmatch, table.concat
local type, pcall, tonumber, getinfo = type, pcall, tonumber, debug.getinfo
local lg = love.graphics

-- ------------------------------------------------------------------ reading the pack
local exact = {}    -- English -> translation
local places = {}   -- English -> { file name -> translation }, for a word that needs another one there
local caps = {}     -- the English in capitals -> translation
local loose = {}    -- the English with its line breaks and runs of spaces as one space -> translation
local heads, tails, middles = {}, {}, {} -- templates by how they start, else by how they end
local templates = {}
local code, spaceless = "en", false

local function fold(s) return upper((gsub(s, "%s+", " "))) end

do
  local at, stop = 1, #packed
  local function take()
    local _, e, n = find(packed, "^(%d+):", at)
    n = tonumber(n)
    at = e + 1 + n
    return sub(packed, e + 1, e + n)
  end
  local rank = 0
  while at <= stop do
    local kind = take()
    if kind == "L" then
      code, spaceless = take(), take() == "1"
    elseif kind == "T" then
      local en, tr = take(), take()
      -- The first entry for a text counts: the game's come before a mod's.
      if exact[en] == nil then
        exact[en] = tr
        local f = fold(en)
        if caps[f] == nil then caps[f] = tr end
        if find(en, "%s%s") or find(en, "\n", 1, true) then
          local l = gsub(en, "%s+", " ")
          if loose[l] == nil then loose[l] = tr end
        end
      end
    elseif kind == "P" then
      local en, file, tr = take(), take(), take()
      places[en] = places[en] or {}
      if places[en][file] == nil then places[en][file] = tr end
    elseif kind == "M" then
      -- Templates come best first: the one with the most fixed text wins.
      rank = rank + 1
      local t = { rank = rank, kinds = take(), lits = {}, out = {} }
      for i = 1, #t.kinds + 1 do t.lits[i] = take() end
      for i = 1, tonumber(take()) do
        local piece = take()
        t.out[i] = sub(piece, 1, 1) == "#" and tonumber(sub(piece, 2)) or sub(piece, 2)
      end
      local first, last = t.lits[1], t.lits[#t.lits]
      local list
      if first ~= "" then
        local key = sub(first, 1, 3)
        heads[key] = heads[key] or {}
        list = heads[key]
      elseif last ~= "" then
        local key = sub(last, -3)
        tails[key] = tails[key] or {}
        list = tails[key]
      else
        list = middles
      end
      list[#list + 1] = t
      templates[rank] = t
    end
  end
end

-- ------------------------------------------------------------------ letters
-- Capitals of the letters string.upper leaves alone, for text the game puts in capitals.
local function capital(c)
  local a, b = byte(c, 1, 2)
  if not b then return c end
  local n = (a - 192) * 64 + b - 128
  if n >= 0xE0 and n <= 0xFE and n ~= 0xF7 then n = n - 32
  elseif n == 0xFF then n = 0x178
  elseif (n >= 0x100 and n <= 0x137 and n ~= 0x131) or (n >= 0x14A and n <= 0x177) then n = n - n % 2
  elseif (n >= 0x139 and n <= 0x148) or (n >= 0x179 and n <= 0x17E) then n = n % 2 == 0 and n - 1 or n
  elseif n >= 0x3B1 and n <= 0x3C9 and n ~= 0x3C2 then n = n - 32
  elseif n >= 0x430 and n <= 0x44F then n = n - 32
  elseif n >= 0x450 and n <= 0x45F then n = n - 80
  else return c end
  return string.char(192 + math.floor(n / 64), 128 + n % 64)
end
local function capitals(s) return (gsub(upper(s), "[\195-\209][\128-\191]", capital)) end

-- A character of a script written without spaces (Chinese, Japanese and their punctuation).
local WIDE = "[\227-\233\239][\128-\191][\128-\191]"

-- A translation with line breaks, for a text the game drew without them.
local STOPS = { ["。"] = true, ["，"] = true, ["！"] = true, ["？"] = true, ["；"] = true, ["："] = true, ["、"] = true, ["）"] = true }
local function on_one_line(s)
  s = gsub(s, "(" .. WIDE .. ")[ \t]*\n%s*", function(c) return STOPS[c] and c or c .. " " end)
  return (gsub(s, "%s*\n%s*", " "))
end

-- ------------------------------------------------------------------ matching
local translate

local SHORT = { Pvt = true, Pfc = true, Cpl = true, Sgt = true, Lt = true, Cpt = true, Capt = true, Maj = true, Col = true,
  Gen = true, St = true, Mr = true, Mrs = true, Dr = true }

-- Where the first sentence end from `at` on is, with more text after it: its first and last
-- character. "J." in "J. Green" is an initial and "Pvt." a rank, not ends; the "K." of "the Vickers
-- K. He fired." is one.
local function sentence_end(s, at)
  while true do
    local a, b = find(s, "[%.!%?]['\"]*%s+", at)
    if not a or b >= #s then return nil end
    local before = sub(s, 1, a - 1)
    local initial = find(before, "%f[%w]%u$") and not find(before, "%f[%w]%u%l%l+ %u$")
    if sub(s, a, a) ~= "." or not (initial or SHORT[match(before, "%a*$")]) then return a, b end
    at = b + 1
  end
end

local function is_value(v, kind)
  if v == "" or #v > 200 or find(v, "\n", 1, true) then return false end
  -- A sentence ends inside it: the template took in more than its own sentence.
  if sentence_end(v, 1) then return false end
  if kind == 35 then return find(v, "%d") ~= nil and not find(v, "[^%d%+%-%.,:]") end -- "#": a number
  return true
end

-- The values of template `t` in `s`, or nil. Every fixed part has to be there, in order, from the
-- first character to the last.
local function values(t, s, lits)
  local kinds = t.kinds
  local n = #kinds
  local first, last = lits[1], lits[n + 1]
  local stop = #s - #last
  if stop <= #first or sub(s, 1, #first) ~= first or sub(s, stop + 1) ~= last then return nil end
  local got, steps = {}, 0
  local function from(i, at)
    if i == n then
      local v = sub(s, at, stop)
      if not is_value(v, byte(kinds, i)) then return false end
      got[i] = v
      return true
    end
    local a, b = find(s, lits[i + 1], at + 1, true)
    while a and b <= stop do
      steps = steps + 1
      if steps > 300 then return false end
      local v = sub(s, at, a - 1)
      if is_value(v, byte(kinds, i)) and from(i + 1, b + 1) then
        got[i] = v
        return true
      end
      a, b = find(s, lits[i + 1], a + 1, true)
    end
    return false
  end
  return from(1, #first + 1) and got or nil
end

local function best(list, s, found, got)
  if list then
    for i = 1, #list do
      local t = list[i]
      if found and found.rank < t.rank then break end
      local v = values(t, s, t.lits)
      if v then return t, v end
    end
  end
  return found, got
end

-- The game shows some texts in capitals: their templates in capitals, best first.
local function in_capitals(s)
  for i = 1, #templates do
    local t = templates[i]
    if not t.caps then
      t.caps = {}
      for k = 1, #t.lits do t.caps[k] = upper(t.lits[k]) end
    end
    local v = values(t, s, t.caps)
    if v then return t, v end
  end
end

local function by_template(s, depth)
  local t, v
  for n = 1, 3 do t, v = best(heads[sub(s, 1, n)], s, t, v) end
  for n = 1, 3 do t, v = best(tails[sub(s, -n)], s, t, v) end
  t, v = best(middles, s, t, v)
  local caps = false
  if not t and not find(s, "%l") then
    t, v = in_capitals(s)
    caps = t ~= nil
  end
  if not t then return nil end
  local out = {}
  for i = 1, #t.out do
    local piece = t.out[i]
    if type(piece) == "number" then
      local value = v[piece]
      out[i] = depth < 3 and translate(value, depth + 1) or value
    else
      out[i] = piece
    end
  end
  return caps and capitals(concat(out)) or concat(out)
end

-- A text without spaces around it as an entry has it; nil when none does.
local function known(s)
  local hit = exact[s]
  if hit then return hit end
  if not find(s, "%l") then
    -- The game shows some texts in capitals.
    hit = caps[fold(s)]
    if hit then
      hit = capitals(hit)
      return find(s, "\n", 1, true) and hit or on_one_line(hit)
    end
  end
  if find(s, " ", 1, true) then
    hit = loose[(gsub(s, "%s+", " "))]
    if hit then return find(s, "\n", 1, true) and hit or on_one_line(hit) end
  end
  -- "mine detector" shown as "Mine detector".
  hit = exact[lower(sub(s, 1, 1)) .. sub(s, 2)]
  if hit then return capitals(match(hit, "^[%z\1-\127\194-\244][\128-\191]*") or "") .. (gsub(hit, "^[%z\1-\127\194-\244][\128-\191]*", "")) end
end
local function whole(s, depth) return known(s) or by_template(s, depth) end

-- Several sentences in one text, each with a translation of its own. All or none: a text half in
-- one language reads worse than one in English.
local function sentences(s, depth)
  local parts, gaps, at = {}, {}, 1
  while true do
    local a, b = sentence_end(s, at)
    if not a then break end
    local text, gap = match(sub(s, at, b), "^(.-)(%s+)$")
    parts[#parts + 1], gaps[#gaps + 1] = text, gap
    at = b + 1
  end
  if #parts == 0 or #parts > 60 then return nil end
  parts[#parts + 1] = sub(s, at)
  local out, i = {}, 1
  while i <= #parts do
    -- "Pvt. Smith is dead." is cut after "Pvt.", and an entry can be two sentences long: the
    -- longest run of sentences with a translation counts.
    local text, done, last = parts[i], nil, i
    local runs = { text }
    while #runs < 4 and last < #parts do
      text = text .. gaps[last] .. parts[last + 1]
      last = last + 1
      runs[#runs + 1] = text
    end
    for n = #runs, 1, -1 do
      done = whole(runs[n], depth)
      if done then last = i + n - 1 break end
    end
    if not done then return nil end
    out[#out + 1] = done
    if last < #parts then out[#out + 1] = spaceless and "" or gaps[last] end
    i = last + 1
  end
  return concat(out)
end

function translate(text, depth)
  if not find(text, "%a") then return text end
  local lead, core, trail = match(text, "^(%s*)(.-)(%s*)$")
  local lines = find(core, "\n", 1, true)
  -- Several sentences go one by one before a template may take the text as a whole.
  local hit = known(core) or not lines and sentences(core, depth) or by_template(core, depth)
  if hit then return lead .. hit .. trail end
  if lines then
    local out, changed = {}, false
    for line in gmatch(core .. "\n", "(.-)\n") do
      local done = translate(line, depth)
      if done ~= line then changed = true end
      out[#out + 1] = done
    end
    return changed and lead .. concat(out, "\n") .. trail or text
  end
  return text
end

-- ------------------------------------------------------------------ what is shown for a text
local cache, cached = {}, 0

-- The translation of a word that has another one in the file that draws it.
local function by_place(spots)
  for level = 4, 16 do
    local info = getinfo(level, "S")
    if not info then return nil end
    local file = match(info.source, "([%w_]+)%.lua$")
    if file and spots[file] then return spots[file] end
  end
end

local function text_for(text)
  local hit = cache[text]
  if hit then return hit end
  local core = match(text, "^%s*(.-)%s*$")
  local spots = places[core]
  if spots then
    local there = by_place(spots)
    if there then return (match(text, "^%s*")) .. there .. (match(text, "%s*$", #(match(text, "^%s*")) + #core + 1)) end
    return exact[core] and translate(text, 0) or text
  end
  local ok, done = pcall(translate, text, 0)
  if not ok or type(done) ~= "string" then done = text end
  -- Texts with a timer or a count in them would fill it.
  if cached >= 6000 then cache, cached = {}, 0 end
  cache[text], cached = done, cached + 1
  return done
end

local function shown(text)
  local t = type(text)
  if t == "string" then return text_for(text) end
  if t == "table" then
    -- { colour, "text", colour, "text" }: a new table only when something in it changes.
    local out
    for i = 1, #text do
      local v = text[i]
      if type(v) == "string" then
        local done = text_for(v)
        if done ~= v and not out then
          out = {}
          for k = 1, #text do out[k] = text[k] end
        end
        if out then out[i] = done end
      end
    end
    return out or text
  end
  return text
end

-- ------------------------------------------------------------------ fonts
-- The game's fonts keep their own letters, height and baseline. The pack's fonts give the letters
-- they lack.
local files = {}
for i = 1, #font_files do
  local ok, file = pcall(love.filesystem.newFileData, font_files[i], "language" .. i .. ".ttf")
  if ok and file then files[#files + 1] = file end
end
font_files = nil

local newFont0, made = lg.newFont, {}
local function complete(font, size)
  if #files == 0 or not font then return font end
  -- A font made with more pixels (a sharp window) needs the pack's with as many, or their letters
  -- come out smaller than its own.
  local dpi = font.getDPIScale and font:getDPIScale() or 1
  local key = size .. "@" .. dpi
  if not made[key] then
    local list = {}
    for i = 1, #files do
      local ok, extra = pcall(newFont0, files[i], size, "normal", dpi)
      if ok and extra then list[#list + 1] = extra end
    end
    made[key] = list
  end
  if #made[key] > 0 then pcall(font.setFallbacks, font, unpack(made[key])) end
  return font
end
local function newFont(a, b, ...)
  local font
  if b == nil and select("#", ...) == 0 then
    if a == nil then font = newFont0() else font = newFont0(a) end
  else
    font = newFont0(a, b, ...)
  end
  return complete(font, type(a) == "number" and a or type(b) == "number" and b or 12)
end
lg.newFont = newFont
lg.setNewFont = function(...)
  local font = newFont(...)
  lg.setFont(font)
  return font
end

-- ------------------------------------------------------------------ line breaks
-- LÖVE breaks lines at spaces, which Chinese and Japanese don't have. Their text is broken here
-- between any two characters, but not before a closing mark or after an opening one.
local start_font = lg.getFont()
complete(start_font, 12)
local methods = getmetatable(start_font).__index
local getWidth0, getWrap0 = methods.getWidth, methods.getWrap

local CLOSING, OPENING = {}, {}
for c in gmatch("、。，．！？：；）》〉」』】〕”’…—·～％),.!?:;%]}", "[%z\1-\127\194-\244][\128-\191]*") do CLOSING[c] = true end
for c in gmatch("（《〈「『【〔“‘([{$", "[%z\1-\127\194-\244][\128-\191]*") do OPENING[c] = true end

local function break_line(font, line, limit, out)
  -- Pieces that stay together: a word, or a character with the marks that belong to it.
  local pieces, word, held = {}, "", ""
  local function add(p) pieces[#pieces + 1] = p end
  for c in gmatch(line, "[%z\1-\127\194-\244][\128-\191]*") do
    local wide = #c == 3 and find(c, WIDE) ~= nil
    if CLOSING[c] and word == "" and held == "" and #pieces > 0 and pieces[#pieces] ~= " " then
      pieces[#pieces] = pieces[#pieces] .. c
    elseif OPENING[c] and (wide or #c == 3) then
      if word ~= "" then add(held .. word) held, word = "", "" end
      held = held .. c
    elseif wide then
      if word ~= "" then add(held .. word) held, word = "", "" end
      add(held .. c)
      held = ""
    elseif c == " " then
      if held .. word ~= "" then add(held .. word) held, word = "", "" end
      add(" ")
    else
      word = word .. c
    end
  end
  if held .. word ~= "" then add(held .. word) end
  local current = ""
  for i = 1, #pieces do
    local p = pieces[i]
    if current ~= "" and getWidth0(font, current .. p) > limit then
      if p ~= " " then
        out[#out + 1] = (gsub(current, " +$", ""))
        current = p
      end
    elseif not (current == "" and p == " " and #out > 0) then
      current = current .. p
    end
  end
  out[#out + 1] = (gsub(current, " +$", ""))
end

local broken = setmetatable({}, { __mode = "k" })
local function fitted(font, text, limit)
  if type(text) ~= "string" or type(limit) ~= "number" or not find(text, WIDE) then return text end
  local by_font = broken[font]
  if not by_font or by_font.n > 2000 then
    by_font = { n = 0 }
    broken[font] = by_font
  end
  local by_limit = by_font[limit]
  if not by_limit then
    by_limit = {}
    by_font[limit] = by_limit
  end
  local hit = by_limit[text]
  if hit then return hit end
  local out = {}
  for line in gmatch(text .. "\n", "(.-)\n") do
    if getWidth0(font, line) <= limit then out[#out + 1] = line else break_line(font, line, limit, out) end
  end
  hit = concat(out, "\n")
  by_limit[text], by_font.n = hit, by_font.n + 1
  return hit
end
local function fitted_any(font, text, limit)
  if not spaceless then return text end
  local ok, done
  if type(text) == "table" then
    -- One colour and one text, as the game draws nearly all of it.
    if #text ~= 2 or type(text[2]) ~= "string" then return text end
    ok, done = pcall(fitted, font, text[2], limit)
    return ok and done ~= text[2] and { text[1], done } or text
  end
  ok, done = pcall(fitted, font, text, limit)
  return ok and done or text
end

-- ------------------------------------------------------------------ the drawing functions
local print0, printf0, newText0 = lg.print, lg.printf, lg.newText
lg.print = function(text, ...) return print0(shown(text), ...) end
lg.printf = function(text, a, b, c, d, ...)
  text = shown(text)
  -- printf(text, x, y, limit, ...) or printf(text, font, x, y, limit, ...)
  if type(a) == "userdata" then return printf0(fitted_any(a, text, d), a, b, c, d, ...) end
  return printf0(fitted_any(lg.getFont(), text, c), a, b, c, d, ...)
end
if newText0 then
  lg.newText = function(font, ...)
    if select("#", ...) == 0 then return newText0(font) end
    return newText0(font, shown((...)), select(2, ...))
  end
end
-- A font measures the text as it is drawn, so what the game centres or shrinks to fit still does.
methods.getWidth = function(font, text, ...) return getWidth0(font, shown(text), ...) end
methods.getWrap = function(font, text, limit, ...) return getWrap0(font, fitted_any(font, shown(text), limit), limit, ...) end

if modded then
  _G.QM = _G.QM or {}
  _G.QM.Language = { code = code, translate = function(text) return shown(text) end }
end
return { code = code, translate = shown, fitted = fitted }
