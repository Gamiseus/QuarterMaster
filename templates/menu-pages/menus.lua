-- Example Mod: a word on the main menu, and the credits page redrawn.
-- Change first: the page names, and what the pages say.
-- Wiki: https://gamiseus.github.io/wiki/settings-keybinds-and-menus/#the-games-menu-pages-qmui
local U = QM.UI

-- A word on the main menu, whichever mod draws that page.
U.over("example_mod", "main", function()
  U.link("EXAMPLE MOD", 478, 16, "center", { run = function() QM.Page.open("about") end }, 16)
end)

-- The credits, in place of the game's.
U.replace("example_mod", "credits", function()
  U.frame("CREDITS", { id = "menu_back" })        -- BACK is the game's own button, by its label
  U.panel(40, 92, 1200, 548)
  U.row("Example Mod", "Your Name", 64, 116, 500)
  if U.button("THANK YOU", 64, 170, 220, 44, { run = function() print("[Example Mod] thanked") end }) then
    U.tip("Thank you", "Writes a line in the log.")
  end
end)
