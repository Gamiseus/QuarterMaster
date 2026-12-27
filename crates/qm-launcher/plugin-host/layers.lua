-- Files of paint programs that keep their layers: Krita (.kra), OpenRaster (.ora), Photoshop (.psd) and Aseprite (.aseprite, .ase).
-- What one sees in the program comes out as one picture. A file that is still being written is an error, and is tried again.
local L = {}
local byte, sub, floor = string.byte, string.sub, math.floor
local fs = love.filesystem

-- Little and big end first, places counted from 1.
local function u16(s, i) local a, b = byte(s, i, i + 1) return a + b * 256 end
local function i16(s, i) local v = u16(s, i) return v > 32767 and v - 65536 or v end
local function u32(s, i) local a, b, c, d = byte(s, i, i + 3) return a + b * 256 + c * 65536 + d * 16777216 end
local function U16(s, i) local a, b = byte(s, i, i + 1) return a * 256 + b end
local function U32(s, i) local a, b, c, d = byte(s, i, i + 3) return a * 16777216 + b * 65536 + c * 256 + d end
local MOST = 16384      -- pixels to a side

-- Krita and OpenRaster: a zip that has the finished picture in it.
local function zip(bytes)
  local data = fs.newFileData(bytes, "layers.zip")
  if not fs.mount(data, "layers.zip", "layers") then error("it isn't whole") end
  local png = fs.read("layers/mergedimage.png")
  fs.unmount(data)
  if not png then error("there is no finished picture in it. Save it as OpenRaster (.ora) instead", 0) end
  return love.image.newImageData(fs.newFileData(png, "layers.png"))
end

-- Photoshop: behind the layers stands the finished picture, a channel after the other.
local function psd(s)
  if sub(s, 1, 4) ~= "8BPS" then error("it is no Photoshop file", 0) end
  local channels, h, w, depth, mode = U16(s, 13), U32(s, 15), U32(s, 19), U16(s, 23), U16(s, 25)
  if U16(s, 5) ~= 1 or mode ~= 3 or depth ~= 8 then error("only RGB with 8 bits can be read: change the mode of the picture", 0) end
  if w > MOST or h > MOST then error("it is too large", 0) end
  local at = 27
  at = at + 4 + U32(s, at)
  -- whether the finished picture is really there
  local stop = at + 4 + U32(s, at)
  at = at + 4
  while at < stop and sub(s, at, at + 3) == "8BIM" do
    local id, name = U16(s, at + 4), byte(s, at + 6)
    local data = at + 7 + name + (name + 1) % 2
    local long = U32(s, data)
    if id == 1057 and byte(s, data + 8) == 0 then error("it was saved without its finished picture: switch on \"Maximize compatibility\"", 0) end
    at = data + 4 + long + long % 2
  end
  at = stop
  local layers = U32(s, at)
  -- a negative number of layers: the fourth channel says what can be seen through
  local clear = channels >= 4 and layers > 0 and U32(s, at + 4) > 0 and i16(sub(s, at + 9, at + 9) .. sub(s, at + 8, at + 8), 1) < 0
  at = at + 4 + layers
  local packed, planes = U16(s, at), {}
  at = at + 2
  if packed == 0 then
    for c = 1, math.min(channels, 4) do planes[c] = sub(s, at + (c - 1) * w * h, at + c * w * h - 1) end
  elseif packed == 1 then
    local row = at + 2 * h * channels
    for c = 1, math.min(channels, 4) do
      local out, n = {}, 0
      for y = 0, h - 1 do
        local last = row + U16(s, at + 2 * ((c - 1) * h + y))
        while row < last do
          local k = byte(s, row)
          if k < 128 then n = n + 1 out[n] = sub(s, row + 1, row + 1 + k) row = row + 2 + k
          else
            if k > 128 then n = n + 1 out[n] = sub(s, row + 1, row + 1):rep(257 - k) end
            row = row + 2
          end
        end
      end
      planes[c] = table.concat(out)
    end
  else error("its finished picture is packed in a way that can't be read", 0) end
  local r, g, b, a = planes[1], planes[2], planes[3], clear and planes[4] or nil
  if #b ~= w * h or a and #a ~= w * h then error("it isn't whole") end
  local out = love.image.newImageData(w, h)
  out:mapPixel(function(x, y)
    local i = y * w + x + 1
    local R, G, B = byte(r, i) / 255, byte(g, i) / 255, byte(b, i) / 255
    if not a then return R, G, B, 1 end
    local A = byte(a, i) / 255
    if A == 0 then return 0, 0, 0, 0 end
    -- it stands on white there
    return math.max(0, (R - 1 + A) / A), math.max(0, (G - 1 + A) / A), math.max(0, (B - 1 + A) / A), A
  end)
  return out
end

-- Aseprite: layers and what is painted on each. Its first frame is taken.
local function aseprite(s)
  if #s < 128 or u32(s, 1) > #s then error("it isn't whole") end
  if u16(s, 5) ~= 0xA5E0 then error("it is no Aseprite file", 0) end
  local w, h, depth, flags, none = u16(s, 9), u16(s, 11), u16(s, 13) / 8, u32(s, 15), byte(s, 29)
  local palette, layers, cels, notes = {}, {}, {}, {}
  local at = 129
  local chunks = u32(s, at + 12)
  if chunks == 0 then chunks = u16(s, at + 6) end
  at = at + 16
  for _ = 1, chunks do
    local long, kind, p = u32(s, at), u16(s, at + 4), at + 6
    if kind == 0x2004 then
      local bits, deep = u16(s, p), u16(s, p + 4)
      local layer = { deep = deep, seen = bits % 2 == 1 and floor(bits / 64) % 2 == 0, opacity = (flags % 2 == 1 and byte(s, p + 12) or 255) / 255, name = sub(s, p + 18, p + 17 + u16(s, p + 16)) }
      -- a group hides and fades what is in it
      for i = #layers, 1, -1 do
        if layers[i].deep < deep then
          layer.seen = layer.seen and layers[i].seen
          if layers[i].group and floor(flags / 2) % 2 == 1 then layer.opacity = layer.opacity * layers[i].opacity end
          break
        end
      end
      layer.group = u16(s, p + 2) == 1
      if layer.seen and not layer.group and u16(s, p + 10) ~= 0 then notes[1] = 'the layer "' .. layer.name .. '" is mixed in another way than Normal, which is left out here' end
      layers[#layers + 1] = layer
    elseif kind == 0x2005 then
      local layer, sort = u16(s, p) + 1, u16(s, p + 7)
      local cel = { layer = layer, x = i16(s, p + 2), y = i16(s, p + 4), opacity = byte(s, p + 6) / 255, over = i16(s, p + 9), order = #cels }
      if sort == 0 or sort == 2 then
        cel.w, cel.h = u16(s, p + 16), u16(s, p + 18)
        local data = sub(s, p + 20, at + long - 1)
        cel.data = sort == 2 and love.data.decompress("string", "zlib", data) or data
        if #cel.data < cel.w * cel.h * depth then error("it isn't whole") end
        cels[#cels + 1] = cel
      elseif layers[layer] and layers[layer].seen then notes[#notes + 1] = 'the layer "' .. layers[layer].name .. '" is made of tiles, which are left out here' end
    elseif kind == 0x2019 then
      local first, last, q = u32(s, p + 4), u32(s, p + 8), p + 20
      for i = first, last do
        palette[i] = { byte(s, q + 2, q + 5) }
        q = q + 6 + (u16(s, q) % 2 == 1 and 2 + u16(s, q + 6) or 0)
      end
    elseif kind == 0x0004 and not next(palette) then
      local i, q = 0, p + 2
      for _ = 1, u16(s, p) do
        local many = byte(s, q + 1)
        i, q = i + byte(s, q), q + 2
        for _ = 1, many == 0 and 256 or many do palette[i] = { byte(s, q), byte(s, q + 1), byte(s, q + 2), 255 } i, q = i + 1, q + 3 end
      end
    end
    at = at + long
  end
  table.sort(cels, function(a, b)
    local p, q = a.layer + a.over, b.layer + b.over
    if p ~= q then return p < q end
    if a.over ~= b.over then return a.over < b.over end
    return a.order < b.order
  end)
  local out = love.image.newImageData(w, h)
  for _, cel in ipairs(cels) do
    local layer, d, cw = layers[cel.layer], cel.data, cel.w
    local x0, y0, x1, y1 = math.max(0, cel.x), math.max(0, cel.y), math.min(w, cel.x + cw), math.min(h, cel.y + cel.h)
    if layer and layer.seen and x1 > x0 and y1 > y0 then
      local fade = layer.opacity * cel.opacity
      out:mapPixel(function(x, y, r, g, b, a)
        local i = ((y - cel.y) * cw + x - cel.x) * depth + 1
        local R, G, B, A
        if depth == 4 then R, G, B, A = byte(d, i, i + 3)
        elseif depth == 2 then R, A = byte(d, i, i + 1) G, B = R, R
        else
          local c = byte(d, i)
          if c == none or not palette[c] then return r, g, b, a end
          R, G, B, A = palette[c][1], palette[c][2], palette[c][3], palette[c][4]
        end
        A = A / 255 * fade
        if A == 0 then return r, g, b, a end
        local all = A + a * (1 - A)
        local under = a * (1 - A) / all
        local over = A / all / 255
        return R * over + r * under, G * over + g * under, B * over + b * under, all
      end, x0, y0, x1 - x0, y1 - y0)
    end
  end
  return out, notes[1]
end

L.KINDS = { kra = zip, ora = zip, psd = psd, aseprite = aseprite, ase = aseprite }

--- The picture a file of that kind shows: ImageData and perhaps what isn't in it. Else nil, why, and whether it is worth another try.
function L.picture(bytes, kind)
  local ok, picture, note = pcall(L.KINDS[kind:lower()], bytes)
  if ok then return picture, note end
  -- a reason meant for people has no place in the code before it
  local code = tostring(picture):match("^.-:%d+: (.*)$")
  return nil, code and "it can't be read" or tostring(picture), code ~= nil
end

return L
