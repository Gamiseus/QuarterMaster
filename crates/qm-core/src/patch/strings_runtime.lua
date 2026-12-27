-- QuarterMaster: the text the game draws (QM.Strings)
-- Much of the game's text is not a text variable but a string written into its code: the
-- campaign's sector names ("OMAHA BEACH"), "DDAY + ", announcements, floating texts. Replacing
-- it where it is drawn reaches all of it and never changes what the code does: once a
-- replacement is set, love.graphics.print, printf and newText (and a font's width and wrap, so
-- centred and wrapped text still fits) are given the text with every replacement made.
--   QM.Strings.set(from, to, { whole = true })  replace text; whole: only a text that is exactly from
--   QM.Strings.remove(from)                    stop replacing it
--   QM.Strings.apply(text)                     a text (or a coloured text table) with them made
--   QM.Strings.setYears(year, late_year)       the war's years in place of the game's 1944 and 1945
--                                              on a fallen soldier's text and in the memorial
do
  _G.QM = _G.QM or {}
  -- The game's language: "en" here, or what language_runtime.lua set up before main.lua.
  --   QM.Language.code             "en", "de", "zh-Hans"
  --   QM.Language.translate(text)  what is shown for a text; the drawing functions do it themselves
  _G.QM.Language = _G.QM.Language or { code = "en", translate = function(text) return text end }
  if not _G.QM.Strings then
    local S = { list = {}, index = {}, cache = {}, cached = 0 }
    _G.QM.Strings = S

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Strings", tostring(msg)) else print("[QM][Strings] " .. tostring(msg)) end
    end

    -- Every occurrence of a plain text (no Lua patterns).
    local function replace_all(text, from, to)
      local out, at = {}, 1
      while true do
        local i, j = string.find(text, from, at, true)
        if not i then break end
        out[#out + 1] = string.sub(text, at, i - 1)
        out[#out + 1] = to
        at = j + 1
      end
      if at == 1 then return text end
      out[#out + 1] = string.sub(text, at)
      return table.concat(out)
    end

    local function replaced(text)
      local hit = S.cache[text]
      if hit then return hit end
      local out = text
      for _, r in ipairs(S.list) do
        if r.whole then
          if out == r.from then out = r.to end
        else
          out = replace_all(out, r.from, r.to)
        end
      end
      -- "Name, 1922 - 1944": a fallen soldier's years, his age kept, in the war's years.
      if S.years then
        local born, year = string.match(out, "(%d%d%d%d) %- (194[45])$")
        local new_year = year and S.years[year]
        if new_year then
          local age = tonumber(year) - tonumber(born)
          out = string.sub(out, 1, #out - #born - 3 - #year) .. tostring(new_year - age) .. " - " .. tostring(new_year)
        end
      end
      -- Texts that change every frame (timers, counts) would fill the cache: start it again.
      if S.cached > 4000 then S.cache, S.cached = {}, 0 end
      S.cache[text] = out
      S.cached = S.cached + 1
      return out
    end

    function S.apply(text)
      if #S.list == 0 and not S.years then return text end
      if type(text) == "string" then return replaced(text) end
      if type(text) == "table" then
        -- printf's coloured text: { {r, g, b}, "text", {r, g, b}, "more", ... }
        local out = {}
        for i, v in ipairs(text) do
          if type(v) == "string" then out[i] = replaced(v) else out[i] = v end
        end
        return out
      end
      return text
    end

    -- Wraps the drawing functions the first time a replacement is set.
    local function wrap()
      if S.wrapped then return end
      local g = _G.love and _G.love.graphics
      if type(g) ~= "table" or type(g.print) ~= "function" then return end
      S.wrapped = true
      local print0, printf0 = g.print, g.printf
      g.print = function(text, ...) return print0(S.apply(text), ...) end
      g.printf = function(text, ...) return printf0(S.apply(text), ...) end
      local newText0 = g.newText
      if type(newText0) == "function" then
        g.newText = function(font, ...)
          if select("#", ...) == 0 then return newText0(font) end
          return newText0(font, S.apply((...)), select(2, ...))
        end
      end
      -- A font measures the text as it will be drawn.
      local ok, font = pcall(function() return g.getFont and g.getFont() end)
      local mt = ok and font and getmetatable(font)
      local methods = mt and type(mt.__index) == "table" and mt.__index
      if methods and type(methods.getWidth) == "function" then
        local width, wrapf = methods.getWidth, methods.getWrap
        methods.getWidth = function(self, text, ...) return width(self, S.apply(text), ...) end
        if type(wrapf) == "function" then
          methods.getWrap = function(self, text, ...) return wrapf(self, S.apply(text), ...) end
        end
      end
    end

    function S.set(from, to, opts)
      if type(from) ~= "string" or from == "" then warn("set: the text to replace is a string, not empty") return false end
      if type(to) ~= "string" then warn("set " .. from .. ": the new text is a string") return false end
      local whole = type(opts) == "table" and opts.whole == true
      local r = S.index[from]
      if r then
        r.to, r.whole = to, whole
      else
        r = { from = from, to = to, whole = whole }
        S.index[from] = r
        S.list[#S.list + 1] = r
        -- Longer texts first, so "ST-LO" inside "ST-LO SECTOR" doesn't stop a rule for the whole.
        table.sort(S.list, function(a, b) return #a.from > #b.from end)
      end
      S.cache, S.cached = {}, 0
      wrap()
      return true
    end

    -- The war's years: `year` for the game's 1944, `late_year` (or `year`) for its 1945. nil
    -- gives the game's back.
    function S.setYears(year, late_year)
      if year == nil then
        S.years = nil
      else
        year = tonumber(year)
        late_year = tonumber(late_year) or year
        if not year or year < 1 or late_year < 1 then warn("setYears: years are whole numbers above 0") return false end
        S.years = { ["1944"] = math.floor(year), ["1945"] = math.floor(late_year) }
        wrap()
      end
      S.cache, S.cached = {}, 0
      return true
    end

    function S.remove(from)
      local r = S.index[from]
      if not r then return end
      S.index[from] = nil
      for i, x in ipairs(S.list) do
        if x == r then table.remove(S.list, i) break end
      end
      S.cache, S.cached = {}, 0
    end

    -- From a mod's [strings] in qm.toml, or a faction's: from = "to" or { to = "...", whole = true }.
    function S.load(mod_id, t)
      for from, v in pairs(t or {}) do
        local ok
        if type(v) == "table" then ok = S.set(from, v.to, v) else ok = S.set(from, v) end
        if not ok then warn(tostring(mod_id) .. ": [strings] " .. tostring(from) .. " left out") end
      end
    end
  end
end
