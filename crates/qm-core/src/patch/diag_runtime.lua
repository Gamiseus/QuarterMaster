-- QuarterMaster: diagnostics (QM.Log, and what the crash handler reads)
--   QM.Log.warn(area, text[, mod_id[, at]])   a "[QM][area] text" line in the log, kept for the
--   QM.Log.error(area, text[, mod_id[, at]])  launcher (runtime-warnings.json) with the mod it
--     is about: mod_id, else the code at `at` ("source:line"), else the code that called
--   QM.Log.where([level])               the first caller outside QuarterMaster: "source:line"
--   QM.Log.mod_at(at)                   the id of the mod whose code is at "source:line", or nil
--   QM.Log.watch_api()                  run once at the end of the startup code: every
--     registering function of the QM tables (define, add, edit, on, ...) notes the names it is
--     given and who called it, so a crash can say which mod's code gave a name
--   QM.Check.ref(kind, name[, mod_id[, where]])   a name a mod gave that must name something
--     the game has once it has loaded: kind "image" (a loaded image) or "global" (anything)
--   QM.Check.run()                      after love.load (the footer): each missing name is a
--     warning with a near match, QM.Check.bad[name] is set so QuarterMaster's own hand-offs
--     leave it out, and the first time the game looks it up anyway the log says so
--   __qm_crash_evidence(msg)            the crash handler's evidence (crash.rs reads it): the
--     stack, the values at the frame that failed, the expressions on its line, and where the
--     mods' data holds those values. Reads with rawget only and calls nothing of the game's.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Log then
    local ok_qm, qm = pcall(require, "qm")
    if not ok_qm or type(qm) ~= "table" then qm = {} end
    local getinfo = debug and debug.getinfo
    local SELF = getinfo and getinfo(1, "S").source or "?"
    local PRELUDE = tonumber(qm.prelude_lines) or 0
    local L = { entries = {}, MAX = 300, dropped = 0 }
    _G.QM.Log = L

    local function clean_row(s)
      s = string.gsub(tostring(s), "[\t\r\n]", " ")
      if #s > 400 then s = string.sub(s, 1, 400) .. "..." end
      return s
    end

    local function is_qm(info)
      return info.source == SELF and (info.currentline or 0) <= PRELUDE
    end

    function L.where(level)
      if not getinfo then return nil end
      for lv = (tonumber(level) or 2) + 1, 40 do
        local info = getinfo(lv, "Sl")
        if not info then return nil end
        if info.what ~= "C" and not is_qm(info) then
          return tostring(info.source) .. ":" .. tostring(info.currentline)
        end
      end
      return nil
    end

    function L.mod_at(at)
      if type(at) ~= "string" or type(qm.mod_at) ~= "function" then return nil end
      local ok, id = pcall(qm.mod_at, at)
      if ok and type(id) == "string" and id ~= "" then return id end
      return nil
    end

    local function add(level, area, text, mod_id, at)
      area, text = tostring(area or "QM"), tostring(text)
      -- The log takes a printed line for an error by the word in it (override_print in sys.rs).
      local word = level == "error" and not text:lower():find("error", 1, true) and "error: " or ""
      print("[QM][" .. area .. "] " .. word .. text)
      if #L.entries >= L.MAX then
        L.dropped = L.dropped + 1
        return
      end
      L.entries[#L.entries + 1] = {
        level = level, area = area, text = text,
        mod = type(mod_id) == "string" and mod_id or nil,
        at = type(at) == "string" and at or L.where(3),
      }
    end
    function L.warn(area, text, mod_id, at) add("warn", area, text, mod_id, at) end
    function L.error(area, text, mod_id, at) add("error", area, text, mod_id, at) end

    -- The kept lines for qm.record_runtime_warnings: level, area, mod, at, text.
    function L.text()
      local out = {}
      for _, e in ipairs(L.entries) do
        out[#out + 1] = table.concat({ e.level, clean_row(e.area), clean_row(e.mod or ""), clean_row(e.at or ""), clean_row(e.text) }, "\t")
      end
      if L.dropped > 0 then out[#out + 1] = "dropped\t" .. L.dropped end
      return table.concat(out, "\n")
    end

    -- Who gave each name: name -> up to 3 { at = "source:line", api = "Pools.edit" }.
    L.owned, L.nowned = {}, 0
    local VERBS = { define = true, add = true, edit = true, on = true, after = true, vehicle = true,
      variant = true, launcher = true, base = true, class_look = true, register = true,
      registerAction = true, change = true, set = true }
    -- Setters of live state (a soldier's resources, a save's values), not registrations.
    local SKIP = { ["Resources.set"] = true, ["Save.set"] = true, ["Bodies.set"] = true }
    local function note(v, at, api, depth, budget)
      if budget.n <= 0 or L.nowned >= 20000 then return end
      budget.n = budget.n - 1
      if type(v) == "string" then
        if #v < 2 or #v > 120 then return end
        local list = L.owned[v]
        if not list then
          list = {}
          L.owned[v] = list
        end
        if #list < 3 then
          for _, e in ipairs(list) do if e.at == at then return end end
          list[#list + 1] = { at = at, api = api }
          L.nowned = L.nowned + 1
        end
      elseif type(v) == "table" and depth < 3 then
        for k, x in next, v do
          if budget.n <= 0 then return end
          note(k, at, api, depth + 1, budget)
          note(x, at, api, depth + 1, budget)
        end
      end
    end
    local function record(api, ...)
      local at = L.where(1)
      if not at then return end
      local budget = { n = 200 }
      for i = 1, math.min(select("#", ...), 3) do
        note((select(i, ...)), at, api, 0, budget)
      end
    end
    function L.watch_api()
      local qmt = rawget(_G, "QM")
      if type(qmt) ~= "table" then return end
      for tname, t in next, qmt do
        if type(t) == "table" and t ~= L and type(tname) == "string" then
          for fname, fn in next, t do
            if VERBS[fname] and type(fn) == "function" then
              local api = tname .. "." .. fname
              if not SKIP[api] then t[fname] = function(...)
                pcall(record, api, ...)
                return fn(...)
              end end
            end
          end
        end
      end
    end

    local C = { refs = {}, bad = {}, done = false }
    _G.QM.Check = C
    C.KINDS = {
      image = { test = function(v) return type(v) == "userdata" end, what = "a loaded image" },
      global = { test = function(v) return v ~= nil end, what = "anything the game has" },
    }

    local function distance(a, b)
      if math.abs(#a - #b) > 2 then return 3 end
      local prev = {}
      for j = 0, #b do prev[j] = j end
      for i = 1, #a do
        local cur, best = { [0] = i }, i
        for j = 1, #b do
          local cost = (string.byte(a, i) == string.byte(b, j)) and 0 or 1
          cur[j] = math.min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + cost)
          if cur[j] < best then best = cur[j] end
        end
        if best > 2 then return 3 end
        prev = cur
      end
      return prev[#b]
    end

    -- A loaded name of the same kind close to `name`: the same letters in another case, the
    -- name with a short "prefix_" added or taken off, or one or two letters apart.
    local function near(name, kind)
      local test = C.KINDS[kind].test
      local lower = string.lower(name)
      local best, best_score = nil, 99
      local seen = 0
      for k, v in next, _G do
        seen = seen + 1
        if seen > 50000 then break end
        if type(k) == "string" and k ~= name and #k <= 80 and test(v) then
          local kl = string.lower(k)
          local score = 99
          if kl == lower then
            score = 0
          elseif string.match(kl, "^[%a]+_(.+)$") == lower or string.match(lower, "^[%a]+_(.+)$") == kl then
            score = 1
          elseif #name >= 4 then
            local d = distance(kl, lower)
            if d <= 2 then score = 1 + d end
          end
          if score < best_score or (score == best_score and best and k < best) then
            best, best_score = k, score
          end
        end
      end
      return best
    end

    local function check(r)
      local kind = C.KINDS[r.kind]
      if kind.test(rawget(_G, r.name)) then return end
      local text = (r.where and (r.where .. ": ") or "") .. "\"" .. r.name .. "\" is not " .. kind.what
      local guess = near(r.name, r.kind)
      if guess then text = text .. "; did you mean \"" .. guess .. "\"?" else text = text .. "." end
      if not C.bad[r.name] then
        C.bad[r.name] = true
        L.warn("Check", text .. " QuarterMaster leaves it out where it hands the name to the game.", r.mod, r.at)
        local watch = rawget(_G, "__qm_missing_watch")
        if type(watch) == "table" then watch[r.name] = { text = text, mod = r.mod } end
      end
    end

    function C.ref(kind, name, mod_id, where)
      if type(name) ~= "string" or not C.KINDS[kind] then return end
      local r = { kind = kind, name = name, mod = type(mod_id) == "string" and mod_id or nil,
        where = type(where) == "string" and where or nil, at = L.where(2) }
      if #C.refs < 5000 then C.refs[#C.refs + 1] = r end
      if C.done then check(r) end
    end

    function C.run()
      C.done = true
      for _, r in ipairs(C.refs) do pcall(check, r) end
      local P = _G.QM.Pools
      if type(P) == "table" and type(P.refresh_items) == "function" then pcall(P.refresh_items) end
    end

    -- Crash evidence. Every row is tab-separated; tabs and line breaks in values become spaces.
    local function clean(s, max)
      s = string.gsub(tostring(s), "[\t\r\n]", " ")
      max = max or 120
      if #s > max then s = string.sub(s, 1, max) .. "..." end
      return s
    end
    local NAMING = { "name", "tag", "id", "type", "kind" }
    local function describe(v)
      local t = type(v)
      if t == "string" then return t, clean(v) end
      if t == "number" or t == "boolean" then return t, tostring(v) end
      if t == "table" then
        local parts = {}
        for _, k in ipairs(NAMING) do
          local x = rawget(v, k)
          if type(x) == "string" or type(x) == "number" then parts[#parts + 1] = k .. "=" .. clean(x) end
        end
        return t, table.concat(parts, " ")
      end
      return t, ""
    end

    -- Evaluates a chain from crash.rs (`a.b[c]["k"][1]`) with rawget, in `scope` then _G.
    -- Returns ok, value; or "nil_at", prefix when a part of it is nil.
    local function eval(s, scope)
      local pos = 1
      local stop = nil
      local function chain()
        local name = string.match(s, "^[%a_][%w_]*", pos)
        if not name then return false end
        pos = pos + #name
        local v
        if scope[name] then v = scope[name].v
        elseif name == "_G" then v = _G
        else v = rawget(_G, name) end
        while true do
          local c = string.sub(s, pos, pos)
          local here = pos
          local key
          if c == "." then
            key = string.match(s, "^[%a_][%w_]*", pos + 1)
            if not key then return false end
            pos = pos + 1 + #key
          elseif c == "[" then
            pos = pos + 1
            local q = string.sub(s, pos, pos)
            local num = string.match(s, "^%-?%d+%.?%d*", pos)
            if num then
              key = tonumber(num)
              pos = pos + #num
            elseif q == '"' or q == "'" then
              local e = string.find(s, q, pos + 1, true)
              if not e then return false end
              key = string.sub(s, pos + 1, e - 1)
              pos = e + 1
            else
              local ok, kv = chain()
              if not ok then return false end
              key = kv
            end
            if string.sub(s, pos, pos) ~= "]" then return false end
            pos = pos + 1
          else
            break
          end
          if v == nil then
            stop = stop or string.sub(s, 1, here - 1)
            return false
          end
          if key == nil then return false end
          if type(v) == "string" then
            v = rawget(string, key)          -- as Lua does: a string's fields are string's
          elseif type(v) == "table" then
            v = rawget(v, key)
          else
            return false
          end
        end
        return true, v
      end
      local ok, v = chain()
      if ok and pos > #s then return true, v end
      if stop then return "nil_at", stop end
      return false
    end

    -- Where the mods' data holds any of `want` (string -> true): their qm.toml tables
    -- (QM.Data) and the active factions' faction.toml.
    local function search(want, rows)
      local nodes, hits = 0, 0
      local function walk(t, path, mod_id, file, depth, seen)
        if seen[t] or depth > 10 or nodes > 20000 or hits >= 40 then return end
        seen[t] = true
        for k, x in next, t do
          nodes = nodes + 1
          if nodes > 20000 or hits >= 40 then return end
          local kp
          if type(k) == "string" then
            kp = string.match(k, "^[%a_][%w_]*$") and ((path == "" and "" or ".") .. k) or ("[" .. string.format("%q", k) .. "]")
          elseif type(k) == "number" then
            kp = "[" .. tostring(k) .. "]"
          else
            kp = "[?]"
          end
          local here = path .. kp
          if type(k) == "string" and want[k] then
            hits = hits + 1
            rows[#rows + 1] = "P\t" .. clean(k) .. "\t" .. clean(mod_id) .. "\t" .. clean(file .. " " .. here)
          end
          if type(x) == "string" and want[x] then
            hits = hits + 1
            rows[#rows + 1] = "P\t" .. clean(x) .. "\t" .. clean(mod_id) .. "\t" .. clean(file .. " " .. here)
          elseif type(x) == "table" then
            walk(x, here, mod_id, file, depth + 1, seen)
          end
        end
      end
      local data = _G.QM and _G.QM.Data
      if type(data) == "table" and type(data.mods) == "table" then
        for mod_id, tables in next, data.mods do
          if type(tables) == "table" then walk(tables, "", tostring(mod_id), "qm.toml", 0, {}) end
        end
      end
      local fr = rawget(_G, "__qm_factions_runtime")
      if type(fr) == "table" and type(fr.factions) == "table" then
        for _, f in next, fr.factions do
          if type(f) == "table" then walk(f, "", tostring(rawget(f, "mod_id")), "faction.toml", 0, {}) end
        end
      end
    end

    _G.__qm_crash_evidence = function(msg)
      if not getinfo then return "" end
      msg = tostring(msg)
      local rows = {}
      local want_file, want_line = string.match(msg, "^(.-):(%d+): ")
      want_line = tonumber(want_line)
      -- Out of stack: fewer frames and no values; reading values needs room.
      local overflow = string.find(msg, "stack overflow", 1, true) ~= nil
      local frames = {}
      for level = 2, overflow and 20 or 60 do
        local info = getinfo(level, "Sln")
        if not info then break end
        frames[#frames + 1] = { level = level, info = info }
      end
      local crash_i = nil
      if want_line then
        for i, f in ipairs(frames) do
          local info = f.info
          if info.what ~= "C" and info.currentline == want_line
              and (info.short_src == want_file or string.sub(info.short_src, -#want_file) == want_file) then
            crash_i = i
            break
          end
        end
      end
      if not crash_i then rows[#rows + 1] = "E\tpartial" end
      local first = crash_i or 1
      for i = first, math.min(#frames, first + (overflow and 11 or 24)) do
        local info = frames[i].info
        rows[#rows + 1] = "F\t" .. (i == crash_i and "1" or "0") .. "\t" .. clean(info.what) .. "\t" .. clean(info.source, 1000)
          .. "\t" .. tostring(info.currentline or -1) .. "\t" .. clean(info.name or "")
      end
      if not crash_i or overflow then return table.concat(rows, "\n") end

      local level = frames[crash_i].level
      local info = frames[crash_i].info
      local scope, strings, nstrings = {}, {}, 0
      local function value(kind, name, v)
        local t, shown = describe(v)
        rows[#rows + 1] = "V\t" .. kind .. "\t" .. clean(name) .. "\t" .. t .. "\t" .. shown
        if t == "string" and #v >= 2 and not strings[v] and nstrings < 30 then
          strings[v] = true
          nstrings = nstrings + 1
        end
      end
      -- The frame's locals (inner ones shadow outer ones of the same name), then its upvalues.
      local locals = {}
      for i = 1, 80 do
        local k, v = debug.getlocal(level, i)
        if not k then break end
        if string.sub(k, 1, 1) ~= "(" then
          scope[k] = { v = v }
          locals[#locals + 1] = k
        end
      end
      for _, k in ipairs(locals) do
        if scope[k] then value("local", k, scope[k].v) end
      end
      local fn = getinfo(level, "f").func
      if fn then
        for i = 1, 60 do
          local k, v = debug.getupvalue(fn, i)
          if not k then break end
          if not scope[k] then
            scope[k] = { v = v }
            value("upvalue", k, v)
          end
        end
      end
      -- The expressions on the failing line (crash.rs reads the line; for a file QuarterMaster
      -- did not change, the line read here is passed along).
      local exprs = ""
      if type(qm.crash_line_exprs) == "function" then
        local ok, e = pcall(qm.crash_line_exprs, info.source, info.currentline)
        if ok and type(e) == "string" then exprs = e end
        if exprs == "" and love and love.filesystem and love.filesystem.read then
          local ok_r, text = pcall(love.filesystem.read, info.short_src)
          if ok_r and type(text) == "string" then
            local n, line = 0, nil
            for l in string.gmatch(text .. "\n", "([^\n]*)\n") do
              n = n + 1
              if n == info.currentline then line = l break end
            end
            if line then
              local ok2, e2 = pcall(qm.crash_line_exprs, info.short_src, info.currentline, line)
              if ok2 and type(e2) == "string" then exprs = e2 end
            end
          end
        end
      end
      local done = {}
      for e in string.gmatch(exprs, "[^\n]+") do
        if not (scope[e] and string.match(e, "^[%a_][%w_]*$")) then
          local ok, v = eval(e, scope)
          if ok == true and not done[e] then
            done[e] = true
            value("expr", e, v)
          elseif ok == "nil_at" and not done[v] then
            done[v] = true
            value("expr", v, nil)
          end
        end
      end
      if nstrings > 0 then
        search(strings, rows)
        for s in next, strings do
          for _, e in ipairs(L.owned[s] or {}) do
            rows[#rows + 1] = "O\t" .. clean(s) .. "\t" .. clean(e.at) .. "\t" .. clean(e.api)
          end
        end
      end
      return table.concat(rows, "\n")
    end

    -- A crash while main.lua itself still runs (a mod's module failing as it is required, a
    -- module that does not compile) comes before the footer's handler: this one reports it
    -- the same way. The footer takes over from it (__qm_errhand_default).
    if love and type(qm.record_lua_crash) == "function" and not rawget(_G, "__qm_early_errhand") then
      local default = love.errorhandler or love.errhand
      local busy = false
      local function early(msg)
        if busy then
          if type(default) == "function" then return default(msg) end
          return
        end
        busy = true
        local trace = debug and debug.traceback and debug.traceback(tostring(msg), 2) or tostring(msg)
        local ok_e, ev = pcall(_G.__qm_crash_evidence, msg)
        local ok_a, summary = pcall(qm.record_lua_crash, tostring(msg), tostring(trace), ok_e and ev or nil)
        local text = tostring(msg)
        if ok_a and type(summary) == "string" and #summary > 0 then
          text = text .. "\n\n[QuarterMaster Crash Attribution]\n" .. summary
        end
        busy = false
        if type(default) == "function" then return default(text) end
      end
      love.errorhandler = early
      love.errhand = early
      rawset(_G, "__qm_early_errhand", early)
      rawset(_G, "__qm_errhand_default", default)
    end
  end
end
