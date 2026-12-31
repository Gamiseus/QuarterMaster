//! The game code the combat events (combat_events_runtime.lua) rely on, checked against the
//! decompiled game: the functions they wrap and their arguments, how the game calls them, and
//! the marks they read.

fn game() -> Option<String> {
    let base = qm_schema::dev_decompile!();
    if !base.join("main.lua").is_file() {
        eprintln!("skipping: decompiled game sources not found");
        return None;
    }
    let mut all = String::new();
    for f in ["urb_engine.lua", "ai.lua", "vehicleEngine.lua", "mnb2.lua"] {
        let text = std::fs::read(base.join("includes").join(f)).unwrap();
        all.push_str(&String::from_utf8_lossy(&text).replace("\r\n", "\n"));
        all.push('\n');
    }
    Some(all)
}

const RUNTIME: &str = include_str!("combat_events_runtime.lua");

/// The body of the game's `function <name>(`, up to the next top-level function.
fn body<'a>(game: &'a str, signature: &str) -> &'a str {
    let at = game
        .find(signature)
        .unwrap_or_else(|| panic!("the game has {signature}"));
    let rest = &game[at..];
    let end = rest[1..].find("\nfunction ").map_or(rest.len(), |e| e + 1);
    &rest[..end]
}

#[test]
fn the_wrapped_functions_are_the_games() {
    let Some(game) = game() else { return };
    for sig in [
        "function death(dude, killerId, outcome)",
        "function soldierHit(arg1, arg2, arg3, arg4, arg5)",
        "function soldierHit2(arg1, arg2, arg3, arg4, arg5)",
        "function vehicleHitBySmallArms(shooter, vehicle, secondary)",
        "function pak36Hit(veh, target)",
        "function cqc(attacker, defender)",
        "function createExplosion(tag, x, y, dad, ribbonSource, memorialSource, smokeOnly)",
        "function fireUpdate()",
        "function soldierAI(soldier, i)",
        "function promoSelectButton()",
        "function skillSelectButton()",
        "function postMissionAdmin()",
        "function convertedId(idzz)",
        "function gib(dude)",
    ] {
        assert_eq!(game.matches(sig).count(), 1, "{sig}");
        let name = sig.trim_start_matches("function").trim();
        let name = &name[..name.find('(').unwrap()];
        assert!(
            RUNTIME.contains(&format!("wrap(\"{name}\"")) || name == "convertedId",
            "the runtime wraps {name}"
        );
    }
    // Queued calls go through _G by name, so a wrapped global is the one called.
    assert!(game
        .contains("_G[queue.action](queue.arg1, queue.arg2, queue.arg3, queue.arg4, queue.arg5)"));
    // Buttons too: promoSelect is called as _G["promoSelectButton"].
    assert!(game.contains("_G[label..\"Button\"]()"));
    assert!(game.contains("\"promoSelect\",\"active\""));
}

#[test]
fn the_arguments_are_as_the_runtime_reads_them() {
    let Some(game) = game() else { return };
    // soldierHit: the shooter's id, then the target's.
    let queued = &game[game.find(".action = \"soldierHit\"").unwrap()..][..900];
    assert!(queued.contains(".arg1 = player.deployedTroops[idz].id"));
    assert!(queued.contains(".arg2 = player.deployedTroops[tgt].id"));
    let hit = body(&game, "function soldierHit(arg1");
    assert!(hit.contains("local idz = convertedId(arg1)"));
    assert!(hit.contains("local tgt = convertedId(arg2)"));
    // soldierHit2: the vehicle's index, then the soldier's.
    let hit2 = body(&game, "function soldierHit2(arg1");
    assert!(hit2.contains("local idz = arg1") && hit2.contains("player.deployedVehicles[idz]"));
    assert!(hit2.contains("local victim = player.deployedTroops[tgt]"));
    assert!(hit2.contains("death(victim)"));
    // The guns' queued hits: (x, y, rotation, shooter). The shooter reaches the explosion as is
    // or through the Campaign memorial's copy (CampaignMemorial.launch); rotation is its dad.
    let list = &RUNTIME[RUNTIME.find("C.HITS = {").unwrap()..];
    let list = &list[..list.find('}').unwrap()];
    let names: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
    assert_eq!(names.len(), 13);
    for name in names {
        let b = body(
            &game,
            &format!("function {name}(arg1, arg2, arg3, arg4, arg5)"),
        );
        let call = &b[b.find("createExplosion(").unwrap_or(0)..];
        assert!(
            call.contains(", arg1, arg2, arg3, ")
                && call[..call.find('\n').unwrap_or(call.len())].contains("arg4"),
            "{name} passes its shooter, arg4, on"
        );
        assert!(b.contains("createExplosion("), "{name} makes an explosion");
    }
    let main_gun = body(&game, "function vehicleMainGunExplo(veh, tgt, dist)");
    // (or the Campaign memorial's copy of the vehicle, which the runtime finds by id)
    assert!(
        main_gun.contains("round.arg3 = math.atan2(")
            && main_gun.contains("round.arg4, round.arg5 = veh,")
    );
    // The explosion keeps its dad: who fired, or the angle the round came at.
    assert!(game.contains("player.explosions[#player.explosions].dad = dad"));
    assert!(body(&game, "function shooterBehind(veh, shooter, tag)")
        .contains("type(shooter) == \"table\" and shooter.rotation or shooter"));
    // Explosions do their damage inside createExplosion, crews and passengers too.
    let boom = body(
        &game,
        "function createExplosion(tag, x, y, dad, ribbonSource, memorialSource, smokeOnly)",
    );
    assert!(boom.contains("exploDamageCheck(dude, player.explosions[#player.explosions])"));
    assert!(boom.contains("spawnAxisTroops(dedx, dedy, \"dead\")"));
}

#[test]
fn the_deaths_and_marks_are_where_the_runtime_looks() {
    let Some(game) = game() else { return };
    // death only marks a soldier whose health is gone, once.
    let d = body(&game, "function death(dude, killerId, outcome)");
    assert!(d.contains("if(dude.health <= 0) then") && d.contains("if(dude.dead == 0) then"));
    // The update calls death on the frame after; a wounded soldier bleeds a point at a time.
    let inf = body(&game, "function infantryUpdate(dt)");
    // (the bleeding one passes the game's own outcome, "bleed")
    assert!(inf.matches("death(player.deployedTroops[i]").count() >= 2);
    assert!(inf.contains("player.deployedTroops[i].health = player.deployedTroops[i].health - 1"));
    assert!(inf.contains("soldierAI(player.deployedTroops[i], i)"));
    // A burning soldier dies in his own update.
    let ai = body(&game, "function soldierAI(soldier, i)");
    assert!(ai.contains("death(soldier, nil, \"burn\")"));
    // Crewing a vehicle and leaving at the map's edge put a soldier at (10000, 10000), dead.
    let off = "player.deployedTroops[i].x = 10000\n                player.deployedTroops[i].y = 10000\n                player.deployedTroops[i].dead = 1";
    assert!(game.contains(off), "crewing");
    assert!(
        game.contains(
            "soldier.x, soldier.y = 10000, 10000\n        soldier.dead, soldier.health = 1, 0"
        ),
        "the trench's touchdown"
    );
    // A crew member killed in the vehicle is put back on the map, health 0 and dead.
    let crew = body(
        &game,
        "function vehicleHitBySmallArms(shooter, vehicle, secondary)",
    );
    assert!(
        crew.contains("player.deployedTroops[w].health = 0")
            && crew.contains("player.deployedTroops[w].dead = 1")
    );
    // gib takes a soldier off the field, alive or not, and soldierHit2 can gib a living one.
    let g = body(&game, "function gib(dude)");
    assert!(g.contains("dude.x = 10000") && g.contains("dude.dead = 1"));
    assert!(body(&game, "function soldierHit2(arg1").contains("gib(victim)"));
    // A promotion raises the chosen soldier's rank by one.
    let promo = body(&game, "function promoSelectButton()");
    assert!(promo.contains(".rank = player.deployedTroops[convertedId(specID)].rank + 1"));
    // A skill level raises the chosen soldier's skillUpgrade by one.
    let skill = body(&game, "function skillSelectButton()");
    assert!(skill
        .contains(".skillUpgrade = player.deployedTroops[convertedId(specID)].skillUpgrade + 1"));
    assert!(game.contains("\"skillSelect\",\"active\""));
    // The battle's end and the marks each way leaves.
    let ends = game
        .lines()
        .filter(|l| l.trim().trim_start_matches("return ") == "postMissionAdmin()")
        .count();
    assert_eq!(ends, 4, "four ends");
    assert!(game.contains("if player.ui_squadLostFade > 255 then"));
    assert!(game.contains("if(player.mnb2Miss < 10) then"));
    assert!(game.contains("player.ui_mapReset = 1\n              player.ui_sack = 0"));
    assert!(game.contains("player.ui_mapReset = 0\n              player.ui_sack = 1"));
    assert!(body(&game, "function postMissionAdmin()").contains("player.gameState = 1"));
}
