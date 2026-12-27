# Ideas and to-do

Everything I want to do with QuarterMaster and the mods around it, and why. These are notes, so expect a mess. If something here looks fun, grab it, just tell me first so two of us don't build the same thing.

- Names like `QM.Art.play` or `QM.profile_code()` for things that don't exist yet are placeholders.
- File and function names are the ones in Mud and Blood 1.0.
- How everything that's already built works: https://gamiseus.github.io/wiki/
- "Done" here means built. Anything marked 4.0.0 comes with that release.

Rule of thumb for what goes where: if it's broad and lots of mods could use it, it's QuarterMaster's. If it only makes sense for one mod, it's that mod's.

# QuarterMaster

Everything in this part is support. QuarterMaster doesn't add formations or new modes to the game itself, it gives mods the helpers to do it and then does nothing until a mod uses them.

## Wiki gaps

For people modding these, since right now they'd have to dig it out of the game's code.

- Classic's bar calls, Trench mode's cards, Classic's score. How the game does these isn't written down anywhere. Look at the `mnb2Call*` functions, `player.trenchSkill` (cards), `player.trench` (how a trench gets taken), and `player.mnb2Experience` and `postMNB2Mission` in `mnb2.lua` (score and rank).

## Battle bar

The Campaign's half of this is done since 4.0.0 (`[hud]` and `QM.Hud`). A mod can hide the faces, the columns, the abilities, the minimap and a few other pieces, and put its own things there. Buttons can have an icon, hover text, a price, a cooldown, a number of uses, a key, menus in menus and a target to click, in rows that wrap when they're full. There are portraits for a squad row of your own, panels, and things on the map you can click. Your own buttons work in Classic and Trench mode too, they just sit above the game's.

What's left is the game's own buttons. Classic has the ones for buying troops and gear, radio calls and all that, plus the TP counter (tactical points, what you buy things with). A mod should get to pick exactly which of those show up, cut some, rewrite them, change the icons, what they do and what they cost.

Prices, TP and every property of the game's own buttons come together in one release. The drag and drop editor can wait. If two mods change the same thing, the later one in the load order wins. If a mod wants its changes to be switchable, that's on the mod (its `config.toml`).

How the game does it: the click areas are rebuilt every 0.05 s in `buttonEngine` (`urb_engine.lua`, about 200 `Button.new` calls), and the pictures are drawn by hand somewhere else at the same coordinates (`displayMNB2` in `mnb2.lua` for Classic, `drawFiles.lua` for the Campaign). Clicks go through `Button.click`, matched on the button's label.

The base:

- Catalogue of the game's bar buttons. A text file with every button per mode and menu: label, icon, price, what it does. A script can pull most of it out, since every button in Classic's menus sits exactly where its picture is drawn. A test holds it to the game's code, the way `vanilla_sounds.txt` does for the game's sounds.
- Classic's bar drawn from the catalogue. Click areas and pictures both built from that one list, looking exactly like it did before. If no mod changes the bar, the game's own code keeps drawing it. It has to work with `QM.Camera` too, zoomed or not.

The game's buttons:

- Remove, hide and reorder single buttons. Right now a mod can only hide whole pieces, and none of Classic's.
- Replace a button's icon, text or action.
- Room for more in the game's menus. Your own rows wrap already, but Classic's Build menu fills the whole row, so a full menu has to wrap upward or get pages.
- Wave control from buttons. Bring the next wave early (the taunt already does that, `spawnMNB2Wave`), hold it back, or queue something for later.

Prices and TP:

- Prices as lookups. Every Classic button checks `player.tp` against its own number, and what it costs gets taken somewhere else, often after you click a target. That's around 130 checks and 110 places that spend. Turn all of those into one lookup, with a test that finds every spot.
- Hover texts that show the real price. The "[3tp]" is just text right now, it knows nothing about the actual price. Keep the number apart from the sentence, or a changed price won't match its translation anymore.
- TP counter: look and place. Icon, position, font, hiding it.
- TP cap and income as keys. The game caps at 20 plus a few ribbons (`giveTp`). `QM.TP` can change it from Lua already, this is the `[hud]` version.
- A resource in place of TP. A mode with its own currency shows that instead. Your own buttons can cost any resource already.
- Gear menu from a pool. The 18 weapons in Gear as a `QM.Pools` pool a mod can add to or cut down.

Campaign:

- Buttons in a Campaign soldier's columns. `QM.Skills.addButton` adds skill levels already. This is any kind of button, plus a mod's own menu per soldier.

Trench mode. 1.0 turned this into a proper deck builder: 12 slots (`player.trenchSkill`), a book of spare cards (`player.trenchBook`), and coins to buy cards and packs with. It's spread over the `trench*.lua` files:

- Trench mode cards: spec. Work out how all of this should look before building it, starting from how 1.0 does it now.
- Trench mode cards: slot count. The 12 is written into the code all over the place (`trench.lua`, `trenchCards.lua`, `trenchLoadout.lua`).
- Trench mode cards: new card kinds. With their own icon, hover card (`drawTrenchCard`) and action, and a chance to turn up (`rollTrenchAbility` picks what you get).
- Trench mode cards: the shop. What's for sale, what's in a pack, prices and coins (`trenchSupply.lua`, `trenchEconomy.lua`).

## Menus

The same idea for everything outside of a battle: the main menu, squad, career, options, records, the briefings, the pause menu and Trench mode's pages. Most of it is done since 3.2.0 (`QM.UI`). A mod can draw its own page in place of any of the game's, the old end screens included, or add to a page, and several mods can do it at once without stealing each other's clicks. The [Classic UI](https://github.com/MnB-Community/Classic-UI) mod redraws every page with it.

What's left is for mods that don't want to draw a whole page themselves. If someone wants to move every little piece of a page around, they can code that.

- One look for all the menus. A mod can set a theme now, but the game's own pages don't follow it, their colours are typed into them. Colours, fonts, button style, frames and backgrounds should be changed in one place. Most of 1.0's menus are drawn with the same file (`trenchUI.lua`), so start there.
- Changing one button on a page. Adding one works. Hiding one of the game's, or giving it another text, picture or action, still means drawing the page yourself.

## Restarting and syncing mods

Some mods load data into the game after launch and need a restart before it does anything. A co-op mod wants the client's mods to match the host's, and the only way to share a set of mods right now is a modpack. That might just be the limit, but I want to look at ways to reload data or restart the game from inside it.

- In-game restart experiment. LÖVE can restart itself in the same process: `qm.reload_patches()` (reads every mod's patch files again), then `love.event.quit("restart")`. Cheap to try. Need to see if Steam survives it, what QuarterMaster remembers, what the launcher thinks happened, and what the save does.
- Requests from the game to the launcher. The game can't ask the launcher for anything today. We're doing it, but any mod could write one of those requests, so the player has to say yes to every single one first.
- Restart through the launcher. Slower but clean, and it can change the mods too. The game leaves a request and exits, the launcher sets up the mods and starts it again.
- `QM.profile_code()`. Lets Lua read the share code of the running profile.
- Mod sync between players. The host's mod sends its share code, the other player's launcher compares it, downloads what's missing from the mod index, makes a profile and restarts. Only mods from the index, since files straight from another player could have anything in them.
- Reloading data without a restart. Everything would have to drop and rebuild whatever mods set up. Probably not worth it, it's here so nobody has to think it through again.

## Sharing, feature names and small launcher stuff

Mods list every QuarterMaster feature they use in `qm_features`, and that list is getting absurdly long. Nobody is really running new mods on an old QuarterMaster anyway since it updates itself. `min_qm`, the oldest version a mod works with, is just easier. If it somehow does hit someone, they update and it's fixed.

QM Engine and `qm lint --fix` fill the list in by themselves now, so at least nobody has to type it. It's still there though.

- Features turned on by use. Some features only switch on if a mod lists them in `qm_features`. If a file uses it, it should just turn on. Factions already work like that.
- Lint asks for `min_qm`. One line with the version a mod needs, instead of a pile of "add X to `qm_features`" messages.
- Wiki for `min_qm`. Rewrite all the "Needs X in `qm_features`" lines to match.
- Desktop shortcut per profile. `qm-launcher.exe --launch <profile id>` works already, it needs a button that makes the shortcut. Someone suggested it, nice to have.

## Sounds

Mostly for variety, and for intensity. Getting a limb blown off should sound different from getting shot in the foot. A round hitting a tank should sound different from one going straight through it.

Sound lines, `QM.Sounds` and faction voices are built. Sound effects are wanted too, but last.

- Voice lines per place: naming the sites. The game picks lines like `_G["alliedHurt" .. randNbr(N)]` in over 500 places. Give each place a name, like `alliedHurt@bettyBlast`.
- Sound lines for one place. Then a mod can change what a guy screams when he's in barbed wire without touching every other time he gets hurt.
- Sound lines by how bad the hit is. One place in the code covers a scratch and a lost leg, so naming the place isn't enough. Pick the line by how much damage it did and what did it, or for a tank if the round bounced, hit or went through. `QM.Damage` has the soldier's half of that now.
- Sound effects per place. Same thing for effects. Low importance.

## Save editor

For testing and for fixing broken saves. People will use it to mess around too, that's fine.

- Safe fields and limits. Go through every soldier and commander field and find out what it can be set to without breaking the save.
- Editable soldiers. The Saves screen reads them already.
- Editable commander numbers. Same careful write as `save_cleanup.rs` (make a backup, change only those bytes, check that the game can load it), and the save gets marked as edited.

## Soldiers and weapons

Weapon looks are done since 4.0.0: beams, your own tracers and casings, and the same for vehicle guns. So are weapons for a mod that isn't a faction (`[[weapons]]` in `qm.toml`), and the numbers a unit's soldiers are made with (`[soldiers]`).

### Other soldier stuff

- Unit art from `qm.toml`. Only factions can do unit art from a file. Nobody asked for this one, but it's already there for factions and someone will want it. A crew mod should be able to dress `tank_crew` without replacing a whole side. Needs a rule for when two mods dress the same unit.
- Impact hits and cover. Arrows, musket balls and cannon balls work (`impact`, `solid_shot`), but they're simple. I want cover that can save you from one, a ball that stops at a wall or after enough bodies, and round shot that bounces.

### Formations

Done since 4.0.0 (`[formations]` and `QM.Formations`). You draw the pattern as text, list the spots, use a function or take a ready shape like `wedge`, and say who goes where. Soldiers take it up on an order, at the start, with a wave, out of a spawn zone or in a garrison, turn with their leader, wait for the slowest and close up when someone goes down. The formations themselves come from mods.

Two things from the original idea are missing:

- Groups inside groups.
- Spots that use cover. A blocked spot gets shifted already, but nobody looks for good cover right next to his.

## Scenes

A mod's campaign can start with an interactive scene instead of a briefing screen, and scenes can chain into more scenes or lead into a mission. Done since 4.0.0 (`[scenes]` and `QM.Scenes`).

A drawn scene is a picture with layers you can pan, zoom and click in. A map scene is a real map without the battle: people who stand, sit, work, walk and talk, a character you walk around with, rooms, locked doors, shops, music, and a fight if there's trouble. An overlay is a menu on top of either one, or on top of a battle. They chain into each other and into a battle, get the result back, and it's all kept in the save. Simple ones need no Lua at all. The `scenes` template is a small camp with a shop, a sergeant to hire, a door and a truck to the front.

So the hub station I had in mind can be built now. You walk into a room, buy something at a terminal, hire a merc, go down to the docking bay and fly to a mission. Same for a camp, a village, a headquarters or a ship.

What's left:

- Squad picker. Your Campaign soldiers or a mod's own roster, you choose who goes. A mod can draw its own, this would be a ready one.
- Hiring without Lua. Hiring somebody works, but the mod has to put him into the next battle itself. He should have his own stats, gear and price and just join your roster. Goes together with the roster from "Campaign worlds".
- People with a day. They have things to do already, but nobody goes to bed at night.
- Scene setup in the Maps view. The map editor builds the map already. Add putting people, terminals, doors and starting spots on it.

## Campaign worlds

What happens between the battles. The Antistasi mode and the merc mode further down both need this, and so would any campaign that isn't a straight line, so it should be a helper instead of getting built twice.

QuarterMaster has none of it yet. There's a first version of the world part in the WH40k mod, and its free play mode runs on it: places, a clock, groups that travel, goods and prices, and factions that make war and peace. It knows nothing about 40k on purpose, so it can move over.

- A map of places. Towns, planets, outposts, whatever they are. Each has an owner, a type, connections, its own data and a state like held, contested, lost or destroyed.
- Time that passes. A clock for the world. It can run while you travel, move a turn per battle, or stop whenever the mod says.
- Groups that move around. Patrols, convoys, armies and traders going from place to place on their own, that you can run into, chase, join or avoid.
- A roster outside the Campaign's squad. People you have with you, with stats, gear, wounds, wages and history, and only some of them come along to a battle.
- Relations. How factions, leaders and towns feel about you and each other, and things that change it.
- Money, stock and prices. What a place makes, wants and charges. Shops read from this.
- Jobs. Who offers it, what it asks, the deadline, the reward, and what happens if you fail or just walk off. Each one sets up its own battle or scene.
- World events. Things that happen by chance or when conditions are met.
- Battles that remember the place. Fight there again and the wrecks, ruins and trenches from last time are still there.
- Battles you're not in. Work out who wins between two groups when you're not there, with losses that make sense.

## New game modes

Done since 4.0.0 (`[[game_modes]]` and `QM.Mode`). A mod's own mode gets a card on the main menu, a page, its own save, its own length and days, a button to its settings, and battles made from a table: map, conditions, enemy, squad, and what wins and loses. The mod gets every result and says what comes next, and that can be a scene. The wiki has a page on it ("Making a game mode") and there's a template (`own-game-mode`).

All of that stands on the Campaign. Someone also asked if a modded Trench mode could be its own thing next to the Campaign and Classic, and that's the part that isn't there:

- Modes that start from Classic or Trench mode. With tactical points, waves by the clock, and Trench mode's trenches and cards.
- Wiki pages and templates for those two.

## Big maps

Taller and longer maps with zoom are done (`tall_maps` and `QM.Camera`, since 3.1.0), except in the landing and Mazocore, which keep the game's own view. Cheeki's [Recon mod](https://github.com/cheekistrelok/MudandBloodRecon) did big maps first. Talk to him before building on how he did it, and credit him.

- Maps with no end. They build ahead of you and drop what's behind. Only thinking about it. 1.0's Mazocore mode does this now (`mazocoreStream.lua`, `worldOrigin.lua`), so build on that.

## Many soldiers at once

Active soldiers cost a lot, both to work out and to draw. I want that load down, from QuarterMaster's side and from PerfKit's.

- Cheaper soldiers for mods with many of them. Profile first to see where the time goes, then helpers from that.
- Threads that follow the load. More going on means more threads. I've heard of it but don't know exactly what it would bring here, so it gets a test first to see if it works and helps at all. LÖVE's threads can't see the game's tables and can't draw, so everything has to be copied over and back.

## Vehicle decorations

A modder asked about this one. Say you draw a bunch of decorations for the Sherman: a few camo wraps, a rucksack rail, a gun rack. It should be able to spawn with set combinations, like wrap 1 with the rail, or wrap 2 with the gun rack. And rules, like the gun rack can go with wrap 1 but only if the rail isn't on, and never with wrap 3. They could be accessories with stats or buffs. Dirt, rust and damage could work the same way. All of it baked onto the vehicle, so if the tank blows up the pieces still have the camo on them. That last bit needs some clever code in the debris maker.

- Dress pieces and sets picked at spawn. A few fixed looks work today: make each one a vehicle variant with its own overlay images, and the game picks one by weight and remembers it in the save. Since 4.0.0 any mod can do that (`[[vehicle_variants]]`). What's missing is pieces that get combined, so nobody has to write out every combination.
- Dress rules in lint and the Vehicles view. Catch rules that can never happen, and preview the combinations.
- Stats and buffs from dress pieces. One vehicle can have its own numbers, variants already do that. A piece should add its own on top.
- Weathering pieces. Dirt, rust and damage by how beat up it is, how long it's been out there, or the map.
- Dress baked into the vehicle. One image per combination, so it costs the same to draw as a plain one.
- Dress on the wreck and the debris.
- The dress picker for soldiers' kit and map objects. Same idea for pouches, helmets, houses with or without shutters.

## Registering soldiers and creatures

QuarterMaster should know about custom soldiers and creatures, whoever made them. Croco's [Modular Soldiers](https://github.com/HappiCroco/modular-soldiers) and my [Modular Creatures](https://github.com/Gamiseus/Modular-Creatures) (not out yet) each keep their own list of what they add, so a mod that wants to react to a custom soldier or a creature has to know which of the two made it and how to ask. If they get registered with QuarterMaster, every mod and event can check for them and hook into them the same way.

- A registry. A mod registers its kind of soldier or creature under an id. Open to any mod, so the next one that does something like this can use it too.
- Checking. Is this soldier one of those, which one, and who else on the map is.
- Hooks and events. `soldier_spawned` only says soldier, crew or corpse right now. Events should say which kind it was, and a mod should be able to listen for just one kind.
- Modular Soldiers and Modular Creatures on it. Both register what they have, and mods made for them don't have to change anything.

It's only the registry. Drawing them, their poses and how they act stay in the mods that do it. I don't want to take everyone's code into QuarterMaster just so it can be hooked.

## Character sprite sets

If your sprites don't line up with vanilla, you need real tooling for it. Which sprites a character uses and in what order: this guy has 2 frames for a melee attack, that one has 6. The timing. Weapon offsets per frame and per weapon, with a standard one for weapons that don't have their own. Anything a sprite could do differently should be covered: posture, body type, not being human at all.

How the size plays is done since 4.0.0 (`[bodies]`): how easy he is to hit, how much cover helps, how far out a blast reaches him, and his click area and circles. The rest probably gets built all at once.

Two mods already cover a good part of this, so look at them first. Croco's [Modular Soldiers](https://github.com/HappiCroco/modular-soldiers) takes poses and frames of a soldier's own from 0.10.0 on, any number of them for a reload or a melee attack, with a walk and a crawl. You can also draw a soldier from shapes instead of painting him, hang extra parts on him like a satchel, say what lies over what in each pose, and change what he holds. There's an editor for all of it in QM Engine. My [Modular Creatures](https://github.com/Gamiseus/Modular-Creatures) (not out yet) does everything that isn't human, with an editor in QM Engine too. This list is for mods that draw their own frames and use neither. A sprite set should go into the same registry as those two.

The game draws one image per state, `_G[soldier.tag .. "_" .. soldier.state]`, and those states are gameplay (the hit lands when `attack1` turns into `attack2`). So a sprite set only picks which picture shows. It never changes the timing of the fight.

- Sprite sets and clips. Any number of frames, with timing, looping, and a fallback when there's no clip for something.
- Anchors per frame. Where the hands, muzzle, back and head are.
- The weapon per frame. Where it sits in his hands, with changes for one weapon or for every weapon held the same way. A weapon can already bring its own frames and say how it's held in each state (`pose`), this is the rest of it.
- Weapons' grip and muzzle points. So the flash comes out of the barrel.
- Packs and launchers on his back, placed by the back anchor.
- Bodies. How big he's drawn, and his shadow.
- Movement and idle clips. Walking and running that match the speed. The game just slides them around in one frame.
- Layers. Legs and torso that turn separately, or a rider on a horse. `QM.Draw` can draw whole soldiers again or in another order since 4.0.0, but knows nothing about their parts.
- Death and corpses. Death animations and different corpse poses. A burnt body in the mod's own look works.
- Directional sprites. 8 drawn directions instead of turning one image, if it turns out to be useful.
- Sprite sheets. Plain grids, or straight out of Aseprite and TexturePacker.
- Sprite set editor in QM Engine. Slice, lay out on a timeline, play it, click to place anchors. The Maps view has form parts to reuse (`launcher-ui/src/screens/modengine/maps/`).
- Sprite set checks. Missing frames, anchors outside the image, odd sizes.
- Sprite set debug overlay and reload. See the anchors in game and pick up changes without restarting.
- `QM.Art.play` and clip events. Play a clip from Lua, and fire an event on a frame for a sound or dust.
- Mask colours for sets. A second image marks which parts get the team colour or the camo, so one set does for every side.

## LÖVE 12 and engine modules

The game runs on LÖVE 11.4. I want to look at what LÖVE 12 would bring, like the launcher having a LÖVE 12 runtime that runs the game on it. That needs mods made for 12 and part of the game rewritten. Scripts could swap out the renamed functions. Not a full answer, but worth looking into. LÖVE 12 isn't released yet.

- LÖVE modules a mod switches on. The game's `conf.lua` turns physics off. If a physics or 3D framework is enabled, QuarterMaster should turn it back on.
- A physics module. LÖVE has Box2D in it and the game never uses it. Build the actual module on top of that: bullets, debris, 3D props. The 3D framework and the ballistics mod both want it, so it goes in QuarterMaster.
- Try the game on LÖVE 12. This comes first, on a nightly build, and Steam before anything else. If Steam or the way QuarterMaster loads itself doesn't work on it, the rest here changes.
- A LÖVE 12 shim. A small script that puts the old function names back on top of the new ones, so the game doesn't notice. It barely uses anything that changed.
- Rewrites for what a shim can't reach. A few window settings.
- Lint for LÖVE 12, and a `love` key in mod.json. Warn about calls that are gone, and mark mods that need 12.
- The launcher's runtime choice. 11.4 or 12, per profile.
- What LÖVE 12 opens. Restarting from inside the game, better 3D, particles on the graphics card, downloads from inside the game.

# Mods

## Squad Tactics

My mod for how your soldiers move on an order and react when they run into the enemy. It's in [MnB-Mods](https://github.com/Gamiseus/MnB-Mods).

- Modern formations. Made with QuarterMaster's formation helpers, which are there since 4.0.0, so this can start. Either an addition to Squad Tactics (more likely) or its own mod.

## PerfKit

- Active soldiers cheaper to run and to draw. The PerfKit half of "Many soldiers at once" above.

## Modular Creatures

My mod for animals, monsters and anything else that isn't human. It's in [Modular-Creatures](https://github.com/Gamiseus/Modular-Creatures). The first version is finished, with the workshop to make creatures in, by itself or as a plugin in QM Engine. It comes out after QuarterMaster 4.0.0, since it needs that.

Mods that want something to ride need this one, QuarterMaster won't get its own cavalry. An animal can have up to 8 seats, the riders keep their weapons and fire them, and aim worse at a gallop. You order the rider or let the animal decide, soldiers can get on and off, there's a charge that runs people down, and you pick what the animal does when its rider dies. A horse comes with the WH40k mod.

Riding ideas that aren't in it, for later:

- Which weapons work up there, and melee on the way past. The Rough Riders in the WH40k mod have a lance that hits on the way past, but that's the mod's own code.
- Someone holding the horses while everyone else fights on foot.
- Infantry that breaks or holds when a charge comes in.
- Bikes. It's made for animals, and nobody has tried a machine with it yet.

## WH40k mod

It's called [Mud and Blood 40000](https://github.com/Gamiseus/MnB-40k) now, and a lot of it is built. There's no release to play yet, and most of it has only been tested by scripts, so expect the numbers to be off for a while. Talk to me before you start on anything here, since the plans are further along than this list and I don't want to spoil the story in public.

What's in it so far:

- Three armies, the Guard, Orks and Tyranids, with all their units, vehicles, support cards and enemy commanders. They really do play differently: Guard officers give orders and hold a line, Orks are bad shots that get scary in a big mob, and Tyranids fall apart when you kill the ones holding the swarm together. Lasguns have their beams.
- A page to pick your army, and one to put a force together.
- A campaign you set up yourself, from 8 battles to no limit. You start at the whole galaxy, zoom in to a planet, pick a site, choose who goes by name, and fight there. There's a short first war for new players. The site decides the map and what's waiting for you, and what you win or lose stays that way.
- A hub to walk around in between battles: the Guard's ship, the Orks' camp and the swarm's nest. Your own people are in it by name, the wounded are in bed, and the dead are on a wall.
- Battles that aren't just waves: escorts, rescues, sabotage, sealing tunnels and a lot more, on 37 maps with 353 battle conditions.
- Its own standalone modes: Skirmish, Last Redoubt, Breach Line, Scenarios, Standing Orders and The Long Vigil. Any army against any army.
- Ranks, ribbons and records for each army, so no Ork gets promoted to Corporal.
- Free play, the merc mode below.

What's left:

- Playing it. The balance isn't there yet, and it needs people on it instead of scripts.
- The written campaigns. Every faction has its own story, goals and ending, and some choices close off the other way. They're built, but they aren't in the first version.
- More factions. An army is one pack (units, weapons, vehicles, planes, support calls, voices, menus and icons), and no mode should care which one it got. Three work like that, and a fourth is being tried right now.
- Forces instead of sides. Two armies of the same faction can fight each other already. Who's friendly changing in the middle of a campaign, or three armies that all fight each other, waits on battles with more than two sides. The game only knows Allied and Axis and QuarterMaster can't change that yet.
- Real sounds and voices. Everything you hear is made by a script right now. `sounds/README.md` in the mod says how to name recordings.
- Art that's still borrowed. The story characters look like the unit they come from.
- More than one era. It starts in the current one (Era Indomitus) since almost everybody is fighting everybody. Others like the Horus Heresy can come later, with their own factions and gear.

### Free play merc mode

Something like Mount and Blade, but in MnB (same initials lol). You start as nobody with a beat up ship and a handful of guys, and nobody tells you what to do. Fly around, take jobs, build a group, pick sides, or end up running your own war. Who you can recruit depends on who likes who. Chaos might be okay with one faction, but definitely not with the Imperium.

It's in, and it can be played from the start to the end. You pick a past, fly around a live map while the war goes on without you, and take contracts, trade, run businesses, hire people and companions, walk around in your ship, take prisoners, work for a faction or start your own. You can help in other people's fights too. Your own people fight your battles, you can pull out of one, and losing isn't the end. Nobody has really played it yet though.

Worth reading: https://mountandblade.fandom.com has how all of this works in the originals, down to the numbers. Two things people complained about there are the same few lines of dialogue and the same few places over and over, so watch out for that.

What's left:

- The arena. You can fight or bet there, but it's a dice roll. It should be a real fight.
- Balance. In the second year nearly everybody gets poorer and the swarm has eaten most of the map, and you lose a lot of people even in battles you win.

## Antistasi style mode

Bigger maps and some custom AI to make something like Antistasi, a mode for Arma 3 where you run a resistance, with the civilians and everything else QuarterMaster has. A couple of broad helpers in QuarterMaster, but mostly built in the mod.

You start with a few guys, a hidden camp and whatever guns you could find. An occupier owns the whole map. You take it back one town, one checkpoint and one stolen truck at a time, and the better you do the harder they hit back. The campaign is one long war on one map, not a list of missions.

Worth reading: https://official-antistasi-community.github.io/A3-Antistasi-Docs/ is their guide and explains how the systems work, including the parts they had to redo. One known flaw they mention themselves: the enemy keeps throwing everything at rebel towns, so you can expand everywhere else in peace. Ours should pick targets better than that.

Campaign worlds are the big piece it still needs from QuarterMaster. Map scenes, game modes, big maps, patrols, zones with an owner, garrisons, and civilians with fighters hidden between them are built.

The map and the war:

- Spec. How the war runs between battles and what a battle in it looks like, worked out before anything gets built.
- The strategic map. Towns, outposts, depots, factories, airfields and radio towers with roads between them. Every place is good for something: factories make money, depots have weapons, airfields are where the planes come from.
- Radio towers. The one that has it gets the towns around it on their side, bit by bit, and the enemy needs his to call for help. Blow it up, or take it and listen in.
- Places that remember. Come back and the wrecks, holes and burned houses are still there. This is "Battles that remember the place" from campaign worlds.
- Who's fighting who is a setting. The occupier, the resistance and the place come from faction mods and get picked when you start, so it can be France, the Eastern Front or something made up without rebuilding the mode. A third side that fights both of you would be good too, once there can be more than two.
- Winning and losing. Win when more than half of the people are behind you and you have all the airfields. Lose when too many of the people are dead.

Your side:

- Headquarters. A hidden camp you can walk around in (a map scene), with your people, your weapons and a map to plan on. The enemy slowly figures out where it is, and then he comes for it. The leader of the resistance lives there, and losing him costs you most of your people and money.
- Civilian support. Every town has an opinion of you. Helping people makes it better, killing civilians or somebody who gave up makes it worse. It decides who joins you and where hidden fighters turn up. Get a town far enough on your side and it rises up, and then you'd better be there to help.
- Recruits and training. Every fighter comes from a town that supports you, so people are the thing you run out of. They start out terrible, and training them costs a lot of money.
- Weapons you have to take. No buying your way out. Pick it up, carry it home, and once you have enough of one kind everybody can have one. Same for vehicles: steal it, fix it, use it until it's gone.
- Undercover. Walk into town in normal clothes with the gun hidden and scout a place before you hit it. Checkpoints, going where a normal guy wouldn't, or a stolen car they know about blows it.
- Holding what you took. Leave some of your own there, build cover, put guns up. You can also send small groups off to watch a road or hit a truck, and the game works out how it went.

The occupier:

- Aggression. Being loud, killing officers and taking bases makes them angrier, laying low cools it off. The angrier they are, the more they attack.
- Better troops as the war goes on. That one goes by how much of the map you hold, and waiting doesn't bring it down. Police and militia first, then real soldiers, then elites, tanks and planes.
- They have to pay for it too. The enemy has a limited amount to spend, and every truck he sends costs him. So beating a big attack buys you time, and hitting his convoys means something.
- Patrols and garrisons that react. Soldiers can already hear a shot, go look and fall back (`QM.AI.plan`). What's missing is raising the alarm and calling for help on the radio, so killing the squad leader or the tower first stops it.
- Getting found by your own guns. Keep firing mortars from one spot and they'll work out where you are.
- Reinforcements and counterattacks. The nearest base sends them, they take time to get there, and that base is weaker while they're gone. When they want a place back, they pick one that's worth it and that you left weak.
- Going after the towns. Push them far enough and they come to punish a town for helping you.

What you do:

- Missions. Free prisoners, kill an officer, rob a bank or a convoy, steal a tank, blow up a bridge, get supplies to a town. They come from what's on the map right now.
- Intel. Papers from an officer, a guy who surrenders, a tapped radio. Tells you when a convoy leaves, how strong a place is or what's coming for you.
- Picking how you go in. Day or night, which side, how many, quiet or loud.

## 3D framework

3D in Lua is possible. A framework that works with the engine's own modules, so it runs natively with the built-in physics and the rest. It helps with 2.5D too: a mix of 2D and 3D things on the field, or 3D things that only act in 2D.

- Proof of concept. One lit model standing where a soldier is, drawn in the right order. LÖVE 11.4 can do it (meshes, a depth buffer, shaders).
- 3D between the 2D layers. A model has to draw over the ground and under a roof. `QM.Draw` hands over the game's soldiers, animals, vehicles and planes since 4.0.0, so try it with that first.
- Models and camera. Loading `.obj`, matching the game's view, shadows.
- 3D things that act in 2D. A 3D wall that still blocks sight and bullets like a normal one (`QM.Structures`).
- Physics on when the framework is on. Goes with "LÖVE modules a mod switches on".

## Ballistics mod

Like RimWorld's Combat Extended. Bullets have real paths and hit body parts, and that does something. In the game right now a shot is just a dice roll (`weaponFiring`), and if it misses it just leaves a tracer. Could use the physics module, and Croco's [Modular Soldiers](https://github.com/HappiCroco/modular-soldiers), which draws a soldier out of separate parts, for the body parts. Builds on `QM.Damage` and the Brutality Framework.

The other half of this is compatibility. Combat Extended's big problem is that nearly every mod with a weapon, armour or a creature in it needs a patch, and they ship more than 700 of them. Other content mods should just work with this one, or close to it. Where they don't, there's a fallback that still works, and an autoconverter that actually works.

What theirs does, so we don't do the same (https://github.com/CombatExtended-Continued/CombatExtended, `GunAutoPatcher.cs` and `GunPatcherUtil.cs`): it has a preset for six kinds of guns and picks one by words in the gun's name or by number ranges. The gun then mostly gets the preset's numbers instead of its own. Weapons that do anything unusual get skipped completely, and whatever didn't match all gets the same preset, no matter what it is. Their patch guide is worth reading too, it lists everything that breaks and why: https://github.com/CombatExtended-Continued/CombatExtended/wiki/Compatibility-Patch-Guide

We have it easier than they do. A QuarterMaster weapon already says which game weapon it's based on, so we start from something known and only work out the difference. This following list is also more large list of what is possible, not the actual spec plans. Definitely going to be a bit simpler overall, going to cut some things (I already cut the weight and bulk, game has a basic bulk system so that's good enough).

Shooting:

- Spec. A quick way to try it is to give every gun `fires`, so each shot is a real thing that flies.
- Bullets that really fly. Speed, drop, spread and height, and they hit whatever is in the way, your own guy included. The height is what decides if it's his head or his leg.
- Accuracy from real things. The weapon, the shooter, his stance, moving, suppression, how long he aimed, light and smoke. Every kind of weapon has a distance where it's the best one.
- Recoil and fire modes. Single, burst and full auto, quick shots or aimed ones. The AI has to pick a sensible one.
- Calibers and ammo types. Ball, armour piercing, tracer, incendiary, buckshot and so on, each with its own damage and penetration.
- Magazines and running dry. Ammo gets carried, reloads take time, and you can grab a magazine off somebody who uses the same one.

Getting hit:

- Penetration and armour. A bullet has so much penetration and armour is so thick. It goes through, goes through weaker, or it doesn't, no armour percentage. Armour wears out as it gets shot. Trying to keep this relatively simple so it doesn't bloat stats and data and cause a need for 100000000 compatibility patches.
- Armour on body parts. A helmet only covers the head. A bullet that got stopped still hurts, so there can be broken bones behind good armour.
- Ricochets. Bullets that bounce, and that keep going weaker after they went through something.
- Cover that's a real thing. The shape and height of the object stops the bullet, there's no cover percentage. Lying behind a low wall works, standing behind it doesn't.
- Fragments. Explosions throw out pieces that fly like bullets, so a trench is worth something.
- Suppression. Close misses count, bigger bullets more. First he aims worse, then he goes for cover even if you told him something else, and when it's really bad he just stays down. Probably wont do running for cover, for player agency, but it's something to consider allowing.
- Wounds and treatment. Bleeding depends on what got hit, and a lung is worse than an arm. A medic can slow it down in the field, which buys time but doesn't fix it. Debuffs until end of mission, healed next mission, maybe?
- Vehicles. The same penetration rules for armour, by side and angle, and what's behind the plate can break: crew, engine, gun, ammo. `QM.Damage.on_vehicle` already says which side got hit and by what, and can change what it costs.
- Melee. Blades and blunt stuff go through the same armour, with parrying.

Working with other mods:

- Compatibility levels. From best to worst: the mod has its own ballistics numbers, somebody made a patch for it, the autoconverter worked it out, or it falls back to the game's own way. Every weapon uses the best one it has, and all four can be in the same battle.
- Optional keys for modders. A few lines in their own files. If the ballistics mod isn't on, nothing happens and nobody needs it installed.
- Small patch files. For mods whose author isn't around. We can ship them, players can too.
- Autoconverter. Runs when the game loads and goes over every weapon, ammo, armour, unit, vehicle and explosive from every mod. It starts from the game weapon each one is based on, which already has good numbers, and moves them by how different the mod made it, so a good weapon stays good and a bad one stays bad. It never goes by the name alone. Hopefully this won't be needed at all if built right.
- Nothing gets skipped. A flamer, laser, bow or launcher gets handled by what it does. If the converter can't tell, it uses that weapon's own numbers in the simplest way.
- Guns that spawn with ammo. Enemies, crates and shops from other mods need the right magazines without the mod knowing ammo exists.
- The converter shows its work. A list of what it made, from what, and how sure it is. Anything it isn't sure about gets marked, and one line overrides it.
- Fallbacks. Something it can't read still shoots and still hurts, with the game's own roll turned into sane damage. A missing number should never crash the game, do zero damage or kill everything in one shot.
- Works through QuarterMaster's tables. If a mod uses weapon kinds, ordnance, buffs and `QM.Damage`, there's nothing to patch, it can just be read. Mods that hook the game's shooting themselves are the hard ones, so find those and list them.
- Tested on real mods. A test range that runs the weapons of every mod on the mod list before and after, and shouts when something got ten times better or worse.
- On and off. Per mod or per unit, and safe to add or remove in the middle of a campaign. Combat Extended needs a new save and can't be taken out again.
- Not killing the frame rate. A few machine guns are a lot of bullets. Only check what's near the path, drop bullets that left the map, and measure it on a big map.

## Brutality Framework

Use Croco's [Modular Soldiers](https://github.com/HappiCroco/modular-soldiers) for a dismemberment mod. Limbs come off like gibs, but the guy stays alive. Good for robot mods, creatures that keep coming at you anyway, and a basic mod on the game's zombies to prove it works. Someone caught in an explosion could lose his legs and an arm and be dying but still alive, with the blood and the voice lines. Needs a lot built in for what other mods will want, all of it exposed as options and none of it mandatory.

Creatures made with my [Modular Creatures](https://github.com/Gamiseus/Modular-Creatures) can lose parts already, each with its own health and what it costs them. This is the same for soldiers, who can't.

- Body parts and their options. Health, chance to hit, chance to gib, resistance, blood capacity, bleed rate with the limb on and with it gone, and whether it can live without its head.
- Damage that lowers combat skill. CBT is the combat stat on the soldier's card. Losing the head (if he can live without it) might only cost a bit of it, while torso damage slowly brings it down from the max. The max itself stays, so if something raises it, everything follows.
- Drawing missing parts. Leave the lost ones out of what Modular Soldiers draws.
- Limbs that come off. From explosions and heavy hits, and they end up on the ground.
- Bleeding and blood colour. Robots and creatures shouldn't bleed red.
- Crawling. And the sprites for it.
- One-armed weapon use. Which weapons still work with one arm, and how badly.
- The zombie example. Made on the zombies from the game's Halloween event.
