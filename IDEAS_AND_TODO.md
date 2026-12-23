# Ideas and to-do

Everything I want to do with QuarterMaster and the mods around it, and why. These are notes, so expect a mess. If something here looks fun, grab it, just tell me first so two of us don't build the same thing.

- Names like `QM.Hud` or `[[game_modes]]` for things that don't exist yet are placeholders.
- File and function names are the ones in Mud and Blood 1.0.
- How everything that's already built works: https://gamiseus.github.io/wiki/

Rule of thumb for what goes where: if it's broad and lots of mods could use it, it's QuarterMaster's. If it only makes sense for one mod, it's that mod's.

# QuarterMaster

Everything in this part is support. QuarterMaster doesn't add formations or cavalry or new modes to the game itself, it gives mods the helpers to do it and then does nothing until a mod uses them.

## Wiki gaps

For people modding these, since right now they'd have to dig it out of the game's code.

- Classic's bar calls, Trench mode's cards, Classic's score. How the game does these isn't written down anywhere. Look at the `mnb2Call*` functions, `player.trenchSkill` (cards), `player.trench` (how a trench gets taken), and `player.mnb2Experience` and `postMNB2Mission` in `mnb2.lua` (score and rank).

## Battle bar

I want helpers for changing every part of the bottom bar, in every game mode. It's a different bar in each one. Campaign has the squad's faces on the bottom left, you can reorder them and click them to open a soldier's skills. Classic has the buttons for buying troops and gear, radio calls and all that, plus the TP counter (tactical points, what you buy things with). A mod should get to pick exactly which buttons show up where and how many, cut some, add some, rewrite them, change the icons, what they do, and how many sub-menus they go through. Rows that grow when they need to, a TP counter you can change, and custom menus that do other stuff: in-game effects, triggering or pre-triggering events, requesting events.

Changing everything is the first release. Prices, TP and every property of the game's own buttons come together, since new buttons need the same data anyway. The drag and drop editor can wait. If two mods change the same thing, the later one in the load order wins. If a mod wants its changes to be switchable, that's on the mod (its `config.toml`).

How the game does it: the click areas are rebuilt every 0.05 s in `buttonEngine` (`urb_engine.lua`, about 200 `Button.new` calls), and the pictures are drawn by hand somewhere else at the same coordinates (`displayMNB2` in `mnb2.lua` for Classic, `drawFiles.lua` for the Campaign). Clicks go through `Button.click`, matched on the button's label.

The base:

- Catalogue of the game's bar buttons. A text file with every button per mode and menu: label, icon, price, what it does. A script can pull most of it out, since every button in Classic's menus sits exactly where its picture is drawn. A test holds it to the game's code, the way `vanilla_sounds.txt` does for the game's sounds.
- Classic's bar drawn from the catalogue. Click areas and pictures both built from that one list, looking exactly like it did before. If no mod changes the bar, the game's own code keeps drawing it. It has to work with `QM.Camera` too, zoomed or not.

Buttons:

- Remove, hide and reorder the game's buttons.
- Replace a button's icon, text or action.
- New buttons. The mod's own, with an icon, hover text and an action.
- Nested menus. The game's go one level deep. Mods should get menus in menus, with Back handled for them.
- Rows that grow. Classic's Build menu already fills the whole row, so a full menu has to wrap upward or get pages.
- `shown_if` and `enabled_if`. Lua functions that decide if a button shows or works.
- Cooldowns and uses per battle. Kept in `QM.Save` so reloading doesn't refresh them.
- Target step. Press the button, then click a soldier, a vehicle or a spot on the map. The game does this with `mousePrompt` numbers, and QuarterMaster hands out its own with `QM.Ordnance.claimPrompt` (9001 and up).
- Prices in any resource. TP, or anything from `QM.Resources`.
- Built-in button actions. Artillery, planes, calling in units, giving a weapon or a buff, placing an object, starting a battle condition, opening a screen. The functions behind all of these exist.
- Wave control from buttons. Bring the next wave early (the taunt already does that, `spawnMNB2Wave`), hold it back, or queue something for later.
- Buttons that raise mod events. One mod's button asks for something, other mods answer with `QM.Events.on`.

Prices and TP:

- Prices as lookups. Every Classic button checks `player.tp` against its own number, and what it costs gets taken somewhere else, often after you click a target. That's around 130 checks and 110 places that spend. Turn all of those into one lookup, with a test that finds every spot.
- Hover texts that show the real price. The "[3tp]" is just text right now, it knows nothing about the actual price. Keep the number apart from the sentence, or a changed price won't match its translation anymore.
- TP counter: look and place. Icon, position, font, hiding it.
- TP cap and income as keys. The game caps at 20 plus a few ribbons (`giveTp`). `QM.TP` can change it from Lua already, this is the `[hud]` version.
- A resource in place of TP. A mode with its own currency shows that instead.
- Gear menu from a pool. The 18 weapons in Gear as a `QM.Pools` pool a mod can add to or cut down.

Campaign:

- Campaign squad row: order and hiding. Sort the faces your own way, or leave some out.
- Buttons in a Campaign soldier's columns. `QM.Skills.addButton` adds skill levels already. This is any kind of button, plus a mod's own menu per soldier.
- A squad row for big squads. Wrap to a second row when the faces don't fit on the screen.

Trench mode. 1.0 turned this into a proper deck builder: 12 slots (`player.trenchSkill`), a book of spare cards (`player.trenchBook`), and coins to buy cards and packs with. It's spread over the `trench*.lua` files:

- Trench mode cards: spec. Work out how all of this should look before building it, starting from how 1.0 does it now.
- Trench mode cards: slot count. The 12 is written into the code all over the place (`trench.lua`, `trenchCards.lua`, `trenchLoadout.lua`).
- Trench mode cards: new card kinds. With their own icon, hover card (`drawTrenchCard`) and action, and a chance to turn up (`rollTrenchAbility` picks what you get).
- Trench mode cards: the shop. What's for sale, what's in a pack, prices and coins (`trenchSupply.lua`, `trenchEconomy.lua`).

Later:

- Bar view in the Mod Engine. Lay the buttons out by dragging them around.

## Menus

The same idea for everything outside of a battle: the main menu, squad, career, options, records, the briefings, the pause menu and Trench mode's pages. A mod should be able to restyle all of it, and add, hide or replace buttons and whole pages. That's as far as I'm taking it, which should be more than enough for just about any mod. If someone wants to move every little piece of a page around, they can code that themselves.

Most of 1.0's menus are drawn with the same file (`trenchUI.lua`), so start there.

- One look for all the menus. Colours, fonts, button style, frames and backgrounds, changed in one place.
- Buttons on the menu pages. Add one, hide one, or change its text, picture and what it does.
- Replacing a page. The mod draws its own page where the game's was, and everything that leads there still works.
- The old end screens. Mission Successful, Squad Lost and Classic's debrief didn't get the new look in 1.0 and are still drawn by hand (`drawState1` in `drawFiles.lua`), so they need their own work.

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
- Sounds view in the Mod Engine. Every game sound with a play button.
- Voice coverage per faction. Shows which lines still play the game's own recordings, so a team that's short on voice actors can record the most played ones first.
- Sound effects per place. Same thing for effects. Low importance.

## Save editor

For testing and for fixing broken saves. People will use it to mess around too, that's fine.

- Safe fields and limits. Go through every soldier and commander field and find out what it can be set to without breaking the save.
- Editable soldiers. The Saves screen reads them already.
- Editable commander numbers. Same careful write as `save_cleanup.rs` (make a backup, change only those bytes, check that the game can load it), and the save gets marked as edited.

## Soldiers and weapons

### Weapon looks

Came out of people asking for a WH40k style mod. Bolters work already (`fires` lets a gun shoot any shell or rocket), and so do guns with no casings (`casing = "none"`). For lasguns my idea was to hook the shot and draw a shape from the muzzle to where it hits.

- `beam`. A line from the muzzle to where the shot ended, on hits too, with an optional glow. The game only leaves a tracer when a shot misses. `soldier_fired` has the shot.
- Custom tracers. A mod's own image and colour instead of the game's five.
- Custom casing images. A mod's own picture for what comes out of the gun.
- Vehicle gun casings. Vehicle guns drop their own, and there's no key to change those yet.

### Other soldier stuff

- Unit art from `qm.toml`. Only factions can do unit art from a file. Nobody asked for this one, but it's already there for factions and someone will want it. A crew mod should be able to dress `tank_crew` without replacing a whole side. Needs a rule for when two mods dress the same unit.
- Impact hits and cover. Arrows, musket balls and cannon balls work (`impact`, `solid_shot`), but they're simple. I want cover that can save you from one, a ball that stops at a wall or after enough bodies, and round shot that bounces.

### Formations

Helpers that let a mod design its own formations. You write the pattern, simple or extremely complicated, QuarterMaster reads it and hooks into where the game puts troops, so they get placed by your pattern. The formations themselves come from mods.

- Formation patterns. A simple one could be a named shape with a spacing (`line`, `wedge`, `column`). A complicated one: slots drawn out in text or listed with offsets, who goes in which slot (gunner on the flank, medic at the back), groups inside groups, what happens with too many or too few guys, or a Lua function that returns the spots.
- Formations on orders, starts and spawns. The same pattern used for a move order, where the squad starts, reinforcements and enemy groups. Turned to face the right way, and shifted when a spot is blocked or right next to good cover. My Squad Tactics mod plans group moves already (`smart_move.lua`), so look there.
- Formations that hold while moving. The harder half. Slowest guy sets the pace, they close the gap when someone goes down, and it comes back together after an obstacle or a fight. `QM.AI.follow` already keeps a group behind its leader in a loose shape, so build on that.

### Cavalry

Same deal, support for it. Troops riding something and still using their weapons while they do. Should work for horses, bikes, or whatever a mod wants to ride.

- Riders and mounts. The mount is its own thing with its own health, speed and sprites, and a soldier sits on it. He's still himself, with his weapon, skills and XP. Drawing it needs the layers from "Character sprite sets".
- Fighting from the saddle. Aiming and shooting while moving, with the mod deciding which weapons work up there, how much worse the aim gets, and melee on the way past.
- Getting on, getting off and losing the mount. An order for it, holding the horses while everyone fights on foot, and what happens to the rider when the horse gets shot. Horses that bolt from fire and explosions.
- Charges. Speed builds up and it hits people on contact. Infantry can break or hold. Soldiers with a hand weapon can charge already (`charge`), this is the mounted one.

## Clicking things in battle

UI you can interact with. Click a radio on the ground, or a soldier, and a panel opens right there in the mission that you can use.

- Click targets. Map objects, soldiers and vehicles get an `on_click`, with an outline and text on hover. The click can't also move or select soldiers. `QM.Camera.button` can put a button on a spot of the map already, but it stays there, it doesn't belong to a soldier or an object.
- Panels. Text, buttons, lists, pictures, a close button, and pausing the game if the mod wants that. The radio in Cheeki's [Recon mod](https://github.com/cheekistrelok/MudandBloodRecon) is a good example: you press R and get a radio with switches, channels and a log.
- One widget set. The same buttons and lists for panels, the battle bar and scenes, so we only build them once.

## Scenes

A mod's campaign could start with an interactive scene instead of a briefing screen, and scenes can chain into more scenes or lead into a mission, using the data from the ones before. There's more than one kind though:

- A drawn scene is a picture you interact with. Like a galaxy view: pick a planet, zoom in, pick your squad, go.
- A map scene is an actual map that loads in and works like a real one, just without a battle. AI walks around on it, and if you have a character you click to move him. Or you have no character and you're just watching the place live.
- An overlay is a menu that opens on top of either one, or on top of a battle. It can pause what's behind it or leave it running.

The example I keep thinking of is a hub station. You walk into one room and use a terminal that's a shop. It pulls up a menu, you buy something, and that changes the scene or your campaign data or whatever. Then you go to the mercenary station and hire a merc who gets added to your roster. Then down to the docking bay to board your ship, where your crew is wandering around doing their thing, and you use the terminal there to fly to a mission.

It's not only for space stations. A camp, a village, a headquarters, a ship or a barracks are all the same thing with different art.

For every kind of scene:

- Scene registry and stack. Open a scene, open another on top, go back. `QM.Menu.allocatePage` only gives you a raw screen.
- Scenes from a file. A mod should be able to set up a simple scene in `qm.toml` (the map or picture, who's there, what you can use, where the exits go) and only need Lua for the clever stuff.
- Scene to battle. The scene starts a battle with its map, waves, squad and whatever else the mod passes on.
- Battle result back to the scene.
- Scene chains in the save. So quitting halfway doesn't lose your place, where you were standing, or what you bought.
- Scenes that remember. What you did changes the place. The merc you hired isn't standing there anymore, or the station's on fire after an attack.
- Music and background sound per scene.

Drawn scenes:

- Scene camera. Pan and smooth zoom.
- Scene layers. Backgrounds that move at different speeds.
- Hotspots and info panels. Clickable spots on a picture.
- Squad picker. Your Campaign soldiers or a mod's own roster, you choose who goes.

Map scenes:

- Map scenes without a battle. Load a map type with no waves, no win or loss, no TP and no battle bar. The scene picks what's switched back on, like whether anyone can shoot. Nothing does this today, a map only ever loads as a battle.
- A character you control. Click to move, the camera follows. Could be one of your soldiers, a character the mod made, or a small group. He carries over from scene to scene with his gear.
- Scenes with no character. Just the camera and a place with people in it. Looking around your base, a view of the front, a living menu background.
- People with something to do. They walk a route, stand at a desk, sit, talk to each other, sleep at night. Routes and patrols exist (`QM.AI.plan`, `QM.AI.patrol`) and civilians can wander around, the rest is new.
- Your roster in the scene. Your actual crew walking around on the ship, with their own looks and names. The medic's in the medbay, the wounded guy is in bed.
- Things you can use. Terminals, doors, crates, people. Walk up or click it, it says what it does, and it can be locked until you have something. This is the click targets from "Clicking things in battle", so it works in a mission too.
- Rooms, doors and exits. A door to another part of the same map, or to another scene, and you come out at the right spot. Roofs that go away when you walk in, and a camera that stays inside the room.
- Talking to people. Lines, choices, conditions and what a choice does. Shows up as a panel or over their heads.
- Trouble in a scene. A quiet scene can turn into a fight and go back after: an ambush in the docking bay, a bar fight, someone breaking in.
- Scene setup in the Maps view. The map editor builds the map already. Add putting people, terminals, doors and starting spots on it.

What you do in them:

- Shops. What's for sale, prices in any resource, how many are left, restocking, selling your own stuff. What's in stock can depend on where you are and how the campaign's going.
- Hiring. People for hire with their own stats, gear and price, who join your roster. Some only show up in some places, or only if they like you.
- Travel. A terminal, map or vehicle that shows where you can go and takes you there, to a mission or another scene, with something in between if the mod wants it.
- Example scene template. A small hub with a shop, someone to hire, one door and a mission to leave for, so people have something to take apart.

## Campaign worlds

What happens between the battles. The Antistasi mode and the merc mode further down both need this, and so would any campaign that isn't a straight line, so it should be a helper instead of getting built twice.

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

A wiki section on making new game modes, with native helpers behind it, and custom settings for everything that can be loaded with a campaign or game mode. Huge task, huge payoff. Someone also asked if a modded Trench mode could be its own thing next to the Campaign and Classic, and this would be the answer.

- Game mode registry. A mode starts from the Campaign, Classic or Trench mode and changes what it wants. `[[modes]]` only gives you a card on the Mods page and a page of text today.
- Mode rules. Map type, waves, squad, starting TP, conditions.
- Mode win, loss and end screen. When it's over, who won, and what the screen after it says.
- Mode progress in the save. Each mode keeps its own, apart from the Campaign's.
- Main menu card. Next to the Campaign, Classic, Mazocore and Trench. Those four are a fixed list in `mainMenu.lua`.
- Settings screen per mode. With the same option types as `config.toml`.
- Game modes with their own Campaign length. `[campaign]` `length` and `days` exist, this ties them to a mode.
- Scene-only modes. Just scenes that lead into battles.
- Wiki: "Making a game mode". Subpages for starting from Classic, Trench mode, the Campaign, or from scratch.
- Templates. One for each of those.

## Big maps

Taller and longer maps with zoom are done (`tall_maps` and `QM.Camera`, since 3.1.0), except in the landing and Mazocore, which keep the game's own view. Cheeki's [Recon mod](https://github.com/cheekistrelok/MudandBloodRecon) did big maps first. Talk to him before building on how he did it, and credit him.

- Maps with no end. They build ahead of you and drop what's behind. Only thinking about it. 1.0's Mazocore mode does this now (`mazocoreStream.lua`, `worldOrigin.lua`), so build on that.

## Vehicle decorations

A modder asked about this one. Say you draw a bunch of decorations for the Sherman: a few camo wraps, a rucksack rail, a gun rack. It should be able to spawn with set combinations, like wrap 1 with the rail, or wrap 2 with the gun rack. And rules, like the gun rack can go with wrap 1 but only if the rail isn't on, and never with wrap 3. They could be accessories with stats or buffs. Dirt, rust and damage could work the same way. All of it baked onto the vehicle, so if the tank blows up the pieces still have the camo on them. That last bit needs some clever code in the debris maker.

- Dress pieces and sets picked at spawn. A vehicle can have overlay images today, but every one on the list always shows. This is the part that picks, and the save remembers what it picked.
- Dress rules in lint and the Vehicles view. Catch rules that can never happen, and preview the combinations.
- Stats and buffs from dress pieces. First find out if one vehicle can have its own numbers. Right now every Sherman shares the same ones.
- Weathering pieces. Dirt, rust and damage by how beat up it is, how long it's been out there, or the map.
- Dress baked into the vehicle. One image per combination, so it costs the same to draw as a plain one.
- Dress on the wreck and the debris.
- The dress picker for soldiers' kit and map objects. Same idea for pouches, helmets, houses with or without shutters.

## Character sprite sets

If your sprites don't line up with vanilla, you need real tooling for it. Which sprites a character uses and in what order: this guy has 2 frames for a melee attack, that one has 6. The timing. Weapon offsets per frame and per weapon, with a standard one for weapons that don't have their own. Anything a sprite could do differently should be covered: posture, body type, not being human at all.

This one probably gets built all at once. The modder also sets how the size plays: how easy it is to hit, and how much cover helps (10% as effective because it's huge, or 50% more).

The game draws one image per state, `_G[soldier.tag .. "_" .. soldier.state]`, and those states are gameplay (the hit lands when `attack1` turns into `attack2`). So a sprite set only picks which picture shows. It never changes the timing of the fight.

- Sprite sets and clips. Any number of frames, with timing, looping, and a fallback when there's no clip for something.
- Anchors per frame. Where the hands, muzzle, back and head are.
- The weapon per frame. Where it sits in his hands, with changes for one weapon or for every weapon held the same way. A weapon can already bring its own frames and say how it's held in each state (`pose`), this is the rest of it.
- Weapons' grip and muzzle points. So the flash comes out of the barrel.
- Packs and launchers on his back, placed by the back anchor.
- Bodies. Scale, shadow, selection circle, click area, plus the hit chance and cover part.
- Movement and idle clips. Walking and running that match the speed. The game just slides them around in one frame.
- Layers. Legs and torso that turn separately, or a rider on a horse.
- Death and corpses. Death animations and different corpse poses.
- Directional sprites. 8 drawn directions instead of turning one image, if it turns out to be useful.
- Sprite sheets. Plain grids, or straight out of Aseprite and TexturePacker.
- Sprite set editor in the Mod Engine. Slice, lay out on a timeline, play it, click to place anchors. The Maps view has form parts to reuse (`launcher-ui/src/screens/modengine/maps/`).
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

- Modern formations. Made with QuarterMaster's formation helpers. Either an addition to Squad Tactics (more likely) or its own mod.

## WH40k mod

People keep asking for one, and QuarterMaster is almost ready for it. Starting the campaign opens a galaxy you can interact with. Pick a planet and it zooms in to show the details, back out and it zooms out so you can pick another. Then a squad picker with your campaign troops, and off to the mission.

I've started on this one and I'm making progress, but it's early. A rough version runs in the game with the game's own art standing in: you pick a force, put a squad together and play the first missions and some of the standalone modes. The galaxy, the hubs, real art and battles with more than two sides aren't there yet. A lot of it waits on the QuarterMaster stuff above, so helping with that helps this. Talk to me before you start on anything here, since the plans are further along than this list and I don't want to spoil the story in public.

Which faction you play is open at the start, and that decides the campaign you get. Every faction gets its own campaign or set of campaigns, and then there's a free play merc mode on top.

The galaxy:

- Galaxy view. Needs scenes.
- Planet zoom.
- Planet data decides the battle. The type and threat of the planet pick the map, waves and conditions.
- Planet state as a campaign map. Taken, contested, lost.
- Squad picker into a planet's mission.

Factions:

- Faction selection. A menu at the start where any faction can be picked, showing how they play, how hard they are and which campaigns they have.
- A campaign or set of campaigns per faction. Their own story, goals and ending. The same war can look completely different from the other side.
- Factions as packs. Units, weapons, vehicles, planes, support calls, voices, menus and icons all come in one pack, and no mode should care which one it got. That's how more factions get added without touching everything else.
- Factions that really play differently. Guard officers give orders and hold a line. Orks are bad shots that get scary in a big mob. Tyranids fall apart when you kill the ones holding the swarm together. Not everybody needs a medic or a radio just because the game has those classes.
- Forces instead of sides. A faction isn't "the Allied one" or "the Axis one". Two armies of the same faction can fight each other, and who's friendly can change in the middle of a campaign. The game only knows Allied and Axis and QuarterMaster can't change that yet, so this waits on battles with more than two sides.
- Lasguns. They need `beam` from "Weapon looks". Bolters work.

The campaigns:

- A hub per faction. The Imperium gets a transport ship, Orks a camp, Tyranids the inside of a hive ship. Same jobs (missions, people, gear, healing, support, history, leaving), completely different place. Map scenes are perfect for this.
- People who stay with you. A barracks with everyone's name, record and wounds, and a wall for the ones you lost. Wounded guys sit out a mission. Missing ones could be rescued.
- Missions that branch. Pick one of two and the other is gone. Losing moves the story on and costs you something later, no reloading until you win.
- Missions that aren't just waves. Escort a fuel truck, carry something out, hold a transmitter, seal tunnels, rescue prisoners.
- Its own standalone modes. Hold out against waves, push a front line sector by sector, a night survival mode, and challenge battles with a special rule. Any faction against any faction.
- Battlefield conditions that fit. Ash storms, spores, no radio, darkness.
- Ranks, ribbons and records per faction. An Ork should not be getting promoted to Corporal.
- More than one era. Start in the current one (Era Indomitus) since almost everybody is fighting everybody. Others like the Horus Heresy can come later, with their own factions and gear.

### Free play merc mode

Something like Mount and Blade, but in MnB (same initials lol). You start as nobody with a beat up ship and a handful of guys, and nobody tells you what to do. Fly around, take jobs, build a group, pick sides, or end up running your own war. Who you can recruit depends on who likes who. Chaos might be okay with one faction, but definitely not with the Imperium.

Most of the world part is from "Campaign worlds" and the places are map scenes, so those come first.

Worth reading: https://mountandblade.fandom.com has how all of this works in the originals, down to the numbers. Two things people complained about there are the same few lines of dialogue and the same few places over and over, so don't copy that part.

You and your group:

- Who you are. A few questions about your past decide your skills, gear, starting guys and who already likes or hates you. Your character is on the field with everyone else, levels up, and can go down.
- Running the group. How many people you can lead depends on your name and your leadership, and everyone costs wages, food and ammo. Winning and getting paid keep morale up, losing and running out of things bring it down. Too low and they start leaving.
- Recruits. A place only gives you people if they like you enough. A fresh one works his way up his faction's troop tree, and you pick which way he goes.
- Who gets along. You can mix factions, but some of them will fight each other, desert, or refuse to join at all. Guys also don't like fighting their own people.
- Companions. Real characters with a name and a story, who like or can't stand each other and the things you do. Your best medic or engineer does that job for the whole group, or you send one off with a few guys to do a contract.
- Your ship. It's your home and your cargo space. Upgrade it, put a medbay or an armoury in it, walk around in it.

The world:

- Free roam. You fly around a live map, and time runs while you move. Other groups are doing the same, and you can chase them, run from them or talk to them. The more you carry, the slower you are.
- Wars that go on without you. Factions attack, lose planets and sign truces, whether you're there or not.
- Leaders with a personality. Every faction has its own, with armies, territory, friends and grudges. They remember you, and an unhappy one can be talked into switching sides.
- Reputation. How well known you are, what each faction and place thinks of you, and if you're known as honorable or as a bastard.
- Places to visit. A market, a merc terminal, somebody in charge to talk to, and a bar where the companions hang around and you can buy information. Trade and peace make a place richer, raids make it poorer, and that changes what it sells and who you can recruit there.
- Trouble. Pirates and deserters to fight at the start, and events like distress calls, ambushes, a plague on board or a mutiny.

Making a living:

- Contracts from the merc terminals. Escorts, bounties, smuggling, rescues, sabotage. With a deadline, some money up front, a price for messing it up and more than one way to finish them.
- Trade. Buy where there's too much and sell where there's none. Wars and raids move the prices. Selling guns you looted should never beat real trading.
- Businesses and the arena. One pays you while you're away, in the other you fight or bet.
- Loot and prisoners. Taking somebody alive takes the right weapons and room to hold him. Then you ransom him, recruit him, hand him over or let him go, and people will notice which one you do.

Picking a side:

- Working for a faction. A merc contract first, for a fixed time and regular pay. Then you can swear in, which gets you land and better troops, and they'll call you when there's a war on.
- Faction politics. Who gets the planet you just took, who leads the next campaign, war or peace. You can get a say in it.
- Your own place. An outpost, a station or a planet. Build it up, put guys in it, and defend it when somebody comes to take it.
- Starting your own faction. Break away, or back somebody who thinks the throne is his. Get leaders to join you first, because everyone else will have an opinion about it.

Battles:

- Bringing what you have. Your group is your reinforcements. Pick who goes in first, the rest come in later, and whoever dies stays dead.
- Other battles. Join one that's already going on and they'll remember it. Or skip an easy one and let your guys handle it, with worse losses than if you were there.
- When you lose. You get knocked out, captured or robbed, and then you escape or get bought out. Companions can get captured too, and you can go and break them out.
- No fixed ending. Set your own goal and retire whenever you want. Settings for how rough it is, including one life only.

## Antistasi style mode

Bigger maps and some custom AI to make something like Antistasi, a mode for Arma 3 where you run a resistance, with the civilians and everything else QuarterMaster has. A couple of broad helpers in QuarterMaster, but mostly built in the mod.

You start with a few guys, a hidden camp and whatever guns you could find. An occupier owns the whole map. You take it back one town, one checkpoint and one stolen truck at a time, and the better you do the harder they hit back. The campaign is one long war on one map, not a list of missions.

Worth reading: https://official-antistasi-community.github.io/A3-Antistasi-Docs/ is their guide and explains how the systems work, including the parts they had to redo. One known flaw they mention themselves: the enemy keeps throwing everything at rebel towns, so you can expand everywhere else in peace. Ours should pick targets better than that.

Some of what it needs is planned for QuarterMaster anyway (campaign worlds and map scenes). Big maps, patrols, zones with an owner, garrisons, and civilians with fighters hidden between them are built.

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
- 3D between the 2D layers. A model has to draw over the ground and under a roof. Not sure yet if that's a hook in QuarterMaster or something the framework does itself.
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
- Vehicles. The same penetration rules for armour, by side and angle, and what's behind the plate can break: crew, engine, gun, ammo.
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

- Body parts and their options. Health, chance to hit, chance to gib, resistance, blood capacity, bleed rate with the limb on and with it gone, and whether it can live without its head.
- Damage that lowers combat skill. CBT is the combat stat on the soldier's card. Losing the head (if he can live without it) might only cost a bit of it, while torso damage slowly brings it down from the max. The max itself stays, so if something raises it, everything follows.
- Drawing missing parts. Leave the lost ones out of what Modular Soldiers draws.
- Limbs that come off. From explosions and heavy hits, and they end up on the ground.
- Bleeding and blood colour. Robots and creatures shouldn't bleed red.
- Crawling. And the sprites for it.
- One-armed weapon use. Which weapons still work with one arm, and how badly.
- The zombie example. Made on the zombies from the game's Halloween event.
