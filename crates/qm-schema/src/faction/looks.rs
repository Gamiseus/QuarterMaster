//! What a shot looks like: `beam`, `tracer` and `casing` of a weapon, a vehicle's `machine_gun`
//! and `main_gun`, and a turret's gun. `looks_runtime.lua` draws them.

use serde::de::{self, value, IntoDeserializer, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};

use super::vanilla;
use crate::manifest::ManifestDiagnostic;

/// `beam`: a line from the muzzle to where the shot ended.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct BeamDef {
    /// `[r, g, b]`, each 0 to 255 (white).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<Vec<f64>>,
    /// Pixels (2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    /// Seconds it takes to fade (0.12).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<f64>,
    /// A light round it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<bool>,
}

/// A tracer or casing of the mod's own.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct LookDef {
    /// An image file in the mod.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Times the image's own size (1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f64>,
    /// `[r, g, b]`, each 0 to 255; a tracer's only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<Vec<f64>>,
    /// The image's full path, as the loader hands it to the game.
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub image_file: Option<String>,
}

/// One of the game's by name, or the mod's own.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(untagged)]
pub enum Look<N> {
    Game(N),
    Own(LookDef),
}

impl<'de, N: Deserialize<'de>> Deserialize<'de> for Look<N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V<N>(std::marker::PhantomData<N>);
        impl<'de, N: Deserialize<'de>> Visitor<'de> for V<N> {
            type Value = Look<N>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str(
                    "a name of the game's, \"none\", or a table with image, scale or colour",
                )
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Look<N>, E> {
                N::deserialize(v.into_deserializer()).map(Look::Game)
            }
            fn visit_map<A: MapAccess<'de>>(self, m: A) -> Result<Look<N>, A::Error> {
                LookDef::deserialize(value::MapAccessDeserializer::new(m)).map(Look::Own)
            }
        }
        d.deserialize_any(V(std::marker::PhantomData))
    }
}

/// `machine_gun` and `main_gun` of a vehicle: what the shots of the game's own guns look like.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GunLook {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beam: Option<BeamDef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracer: Option<Look<super::Tracer>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub casing: Option<Look<super::Casing>>,
    /// `[x, y]` from the middle of the vehicle, as `fires`' muzzle: where the beam starts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub muzzle: Option<[f64; 2]>,
}

fn colour_ok(c: &[f64]) -> bool {
    c.len() == 3 && c.iter().all(|v| (0.0..=255.0).contains(v))
}

/// Checks one gun's looks; `exists` says whether an image is there. What is wrong is an error.
pub fn check_looks(
    at: &str,
    beam: Option<&BeamDef>,
    tracer: Option<&Look<super::Tracer>>,
    casing: Option<&Look<super::Casing>>,
    exists: &dyn Fn(&str) -> bool,
    diags: &mut Vec<ManifestDiagnostic>,
) {
    let mut err = |m: String| diags.push(ManifestDiagnostic::error(m));
    if let Some(b) = beam {
        if b.colour.as_ref().is_some_and(|c| !colour_ok(c)) {
            err(format!("{at}.beam.colour: [r, g, b], each 0 to 255."));
        }
        if b.width.is_some_and(|w| !(0.5..=40.0).contains(&w)) {
            err(format!("{at}.beam.width: pixels, 0.5 to 40."));
        }
        if b.time.is_some_and(|t| !(0.02..=5.0).contains(&t)) {
            err(format!("{at}.beam.time: seconds, 0.02 to 5."));
        }
    }
    let own = |l: Option<&LookDef>, key: &str, err: &mut dyn FnMut(String)| {
        let Some(l) = l else { return };
        if l.scale.is_some_and(|s| !(0.01..=20.0).contains(&s)) {
            err(format!("{at}.{key}.scale: 0.01 to 20."));
        }
        if key == "casing" && l.colour.is_some() {
            err(format!(
                "{at}.casing.colour: is a tracer's; colour the image."
            ));
        } else if l.colour.as_ref().is_some_and(|c| !colour_ok(c)) {
            err(format!("{at}.{key}.colour: [r, g, b], each 0 to 255."));
        }
        match &l.image {
            Some(f) => {
                let rel = f.replace('\\', "/");
                let lower = rel.to_ascii_lowercase();
                if !vanilla::IMAGE_EXTS
                    .iter()
                    .any(|e| lower.ends_with(&format!(".{e}")))
                {
                    err(format!(
                        "{at}.{key}.image: \"{f}\" is not an image file (png, jpg or bmp)."
                    ));
                } else if rel.split('/').any(|c| c == "..") || !exists(&rel) {
                    err(format!(
                        "{at}.{key}.image: there is no file {rel} in the mod."
                    ));
                }
            }
            None if key == "casing" => err(format!("{at}.casing: a table needs image.")),
            None if l.colour.is_none() => {
                err(format!("{at}.tracer: a table needs image or colour."))
            }
            None => {}
        }
    };
    let tracer = match tracer {
        Some(Look::Own(l)) => Some(l),
        _ => None,
    };
    let casing = match casing {
        Some(Look::Own(l)) => Some(l),
        _ => None,
    };
    own(tracer, "tracer", &mut err);
    own(casing, "casing", &mut err);
}

/// `check_looks` for a vehicle's `machine_gun` or `main_gun` (a shell has no tracer or casing
/// key of its own: the beam stands in for its tracer).
pub fn check_gun_look(
    at: &str,
    g: &GunLook,
    main: bool,
    exists: &dyn Fn(&str) -> bool,
    diags: &mut Vec<ManifestDiagnostic>,
) {
    check_looks(
        at,
        g.beam.as_ref(),
        g.tracer.as_ref(),
        g.casing.as_ref(),
        exists,
        diags,
    );
    if g.muzzle.is_some_and(|m| m.iter().any(|n| !n.is_finite())) {
        diags.push(ManifestDiagnostic::error(format!(
            "{at}.muzzle: [x, y] in game pixels."
        )));
    }
    if main && (g.tracer.is_some() || g.casing.is_some()) {
        diags.push(ManifestDiagnostic::error(format!(
            "{at}: a main gun takes beam and muzzle; tracer and casing are a machine gun's."
        )));
    }
}

/// Every image the looks name, for the caller to put a full path in.
pub fn look_images(looks: [Option<&mut LookDef>; 2]) -> impl Iterator<Item = &mut LookDef> {
    looks.into_iter().flatten().filter(|l| l.image.is_some())
}

fn colour() -> Value {
    json!({ "type": "array", "items": { "type": "number", "minimum": 0, "maximum": 255 }, "minItems": 3, "maxItems": 3, "description": "[r, g, b], each 0 to 255." })
}

/// The JSON Schema of `beam`.
pub fn beam_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "description": "A line from the muzzle to where the shot ended, on hits and misses; a wall behind the target stops a miss. The weapon leaves no tracer then unless it sets one. Needs weapon_looks in qm_features.",
        "properties": {
            "colour": colour(),
            "width": { "type": "number", "minimum": 0.5, "maximum": 40, "default": 2, "description": "Pixels." },
            "time": { "type": "number", "minimum": 0.02, "maximum": 5, "default": 0.12, "description": "Seconds it takes to fade." },
            "glow": { "type": "boolean", "default": false, "description": "A light round the line." }
        }
    })
}

fn look_schema(names: &[&str], what: &str, tinted: bool) -> Value {
    let mut keys = json!({
        "image": { "type": "string", "description": "An image file in the mod." },
        "scale": { "type": "number", "minimum": 0.01, "maximum": 20, "default": 1, "description": "Times the image's own size." }
    });
    if tinted {
        keys["colour"] = colour();
    }
    json!({
        "description": what,
        "anyOf": [
            { "type": "string", "enum": names },
            { "type": "object", "additionalProperties": false, "properties": keys }
        ]
    })
}

/// The JSON Schema of `tracer`.
pub fn tracer_schema() -> Value {
    look_schema(
        &["normal", "red", "armor_piercing", "incendiary", "heavy", "none"],
        "The tracer a miss leaves: one of the game's, none, or the mod's own image and colour (needs weapon_looks in qm_features). A soldier's special rounds keep theirs.",
        true,
    )
}

/// The JSON Schema of `casing`.
pub fn casing_schema() -> Value {
    look_schema(
        &["shell", "small_shell", "big_shell", "shotgun_shell", "none"],
        "The casing each shot drops: one of the game's, none, or the mod's own image (needs weapon_looks in qm_features).",
        false,
    )
}

/// The JSON Schema of a vehicle's `machine_gun` or `main_gun`.
pub fn gun_look_schema(main: bool) -> Value {
    let mut keys = json!({
        "beam": beam_schema(),
        "muzzle": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2, "description": "[x, y] in game pixels from the middle of the vehicle, turned with the gun: where the beam starts." }
    });
    if !main {
        keys["tracer"] = tracer_schema();
        keys["casing"] = casing_schema();
    }
    json!({
        "type": "object",
        "additionalProperties": false,
        "description": if main { "What the shots of its main gun look like. Needs weapon_looks in qm_features." } else { "What the shots of the game's machine guns on it look like. Needs weapon_looks in qm_features." },
        "properties": keys
    })
}
