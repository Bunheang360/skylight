//! Local storage and validation for user-created custom themes.
//!
//! Stored separately from `settings.txt` under:
//! ```text
//! Skylight/custom-themes/
//! ├── themes.json
//! ├── images/
//! └── previews/
//! ```

use crate::config::Config;
use crate::i18n::{fill, tr};
use crate::theme::{
    from_hsv, hex, to_hsv, unhex, Art, Back, Corner, Spot, Theme, BLUR, COVER, LENT, LIGHT, PEN,
    ROUND, VIVID, ZOOM,
};
use serde_json::{json, Map, Value};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_NAME: usize = 48;
static NEXT_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub back: Back,
    pub tint: [u8; 3],
    pub cover: u32,
    pub blur: u32,
    pub vivid: u32,
    pub edge: u32,
    pub shine: u32,
    pub line: [u8; 3],
    pub pen: u32,
    pub corner: Corner,
    pub round: u32,
    pub snow: bool,
    pub tree: bool,
    pub ribbon: bool,
    pub angel: bool,
    /// Bare filename stored inside `custom-themes/images/`.
    pub image: Option<String>,
    pub spot: Spot,
}

impl CustomTheme {
    pub fn new(id: String, name: String) -> Self {
        Self {
            id,
            name: tidy_name(&name),
            back: Back::Solid,
            tint: [18, 22, 34],
            cover: 50,
            blur: 18,
            vivid: 120,
            edge: 40,
            shine: 18,
            line: [255, 255, 255],
            pen: 1,
            corner: Corner::Round,
            round: 28,
            snow: false,
            tree: false,
            ribbon: false,
            angel: false,
            image: None,
            spot: Spot::default(),
        }
    }

    /// A theme that starts as the island looks now. Its picture is copied into
    /// the store, so the two never depend on each other.
    pub fn from_theme(id: String, name: String, theme: &Theme, store: &CustomStore) -> Self {
        let image = match theme.art() {
            Some(Art::File(path)) => store.import_image(Path::new(&path)).ok(),
            Some(Art::Own(kit)) => store.import_bytes(crate::sources::picture::packed(kit)).ok(),
            None => None,
        };
        // Without its picture that theme is a plain colour.
        let back = match theme.back {
            Back::Picture if image.is_none() => Back::Solid,
            back => back,
        };
        Self {
            back,
            tint: theme.tint,
            cover: theme.cover,
            blur: theme.blur,
            vivid: theme.vivid,
            edge: theme.edge,
            shine: theme.shine,
            line: theme.line,
            pen: theme.pen,
            corner: theme.corner,
            round: theme.round,
            snow: theme.snow,
            tree: theme.tree,
            ribbon: theme.ribbon,
            angel: theme.angel,
            image,
            spot: theme.spot(),
            ..Self::new(id, name)
        }
        .tidy()
    }

    /// The look of this theme over `base`, whose pictures all stay.
    pub fn to_theme(&self, store: &CustomStore, base: &Theme) -> Theme {
        let mut theme = base.clone();
        theme.back = self.back;
        theme.tint = self.tint;
        theme.cover = self.cover;
        theme.blur = self.blur;
        theme.vivid = self.vivid;
        theme.edge = self.edge;
        theme.shine = self.shine;
        theme.line = self.line;
        theme.pen = self.pen;
        theme.corner = self.corner;
        theme.round = self.round;
        theme.snow = self.snow;
        theme.tree = self.tree;
        theme.ribbon = self.ribbon;
        theme.angel = self.angel;
        theme.kept = None;
        theme.kit = None;
        theme.lent = true;
        theme.spots[LENT] = self.spot;
        theme.pictures[LENT] = self
            .image
            .as_deref()
            .and_then(|name| store.image_path(name))
            .map(|p| p.to_string_lossy().into_owned());
        theme.tidy()
    }

    pub fn summary(&self) -> String {
        let back = match self.back {
            Back::Solid => tr("Solid"),
            Back::Glass => tr("Glass"),
            Back::Picture if self.image.is_some() => tr("Picture"),
            Back::Picture => tr("Picture (missing)"),
        };
        let shape = tr(corner_label(self.corner));
        format!("{back} \u{b7} {shape}")
    }

    pub fn tidy(mut self) -> Self {
        self.name = tidy_name(&self.name);
        self.blur = self.blur.clamp(BLUR.0, BLUR.1);
        self.cover = self.cover.clamp(COVER.0, COVER.1);
        self.vivid = self.vivid.clamp(VIVID.0, VIVID.1);
        self.edge = self.edge.min(100);
        self.shine = self.shine.min(100);
        self.pen = self.pen.clamp(PEN.0, PEN.1);
        self.round = self.round.clamp(ROUND.0, ROUND.1);
        self.spot = Spot {
            zoom: self.spot.zoom.clamp(ZOOM.0, ZOOM.1),
            across: self.spot.across.min(100),
            down: self.spot.down.min(100),
        };
        self.image = self.image.and_then(|s| sanitize_image_name(&s));
        let (h, s, v) = to_hsv(self.tint);
        if v > LIGHT + 0.01 && !(self.back == Back::Solid && self.tint == crate::theme::PAPER) {
            self.tint = from_hsv(h, s, LIGHT);
        }
        self
    }

    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "back": back_to_str(self.back),
            "tint": hex(self.tint),
            "cover": self.cover,
            "blur": self.blur,
            "vivid": self.vivid,
            "edge": self.edge,
            "shine": self.shine,
            "line": hex(self.line),
            "pen": self.pen,
            "corner": corner_to_str(self.corner),
            "round": self.round,
            "snow": self.snow,
            "tree": self.tree,
            "ribbon": self.ribbon,
            "angel": self.angel,
            "image": self.image,
            "spot": {
                "zoom": self.spot.zoom,
                "across": self.spot.across,
                "down": self.spot.down,
            }
        })
    }

    fn from_json(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        let id = obj.get("id")?.as_str()?.trim();
        if id.is_empty() || id.len() > 80 {
            return None;
        }
        let name = obj.get("name")?.as_str()?;
        let back = obj.get("back").and_then(Value::as_str).and_then(back_from_str)?;
        let tint = obj.get("tint").and_then(Value::as_str).and_then(unhex)?;
        let line = obj.get("line").and_then(Value::as_str).and_then(unhex)?;
        let num = |key: &str, default: u32| -> u32 {
            obj.get(key)
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(default)
        };
        let flag = |key: &str| obj.get(key).and_then(Value::as_bool).unwrap_or(false);
        let corner = obj
            .get("corner")
            .and_then(Value::as_str)
            .and_then(corner_from_str)
            .unwrap_or(Corner::Round);
        let image = match obj.get("image") {
            Some(Value::String(s)) => sanitize_image_name(s),
            _ => None,
        };
        let spot_obj = obj.get("spot").and_then(Value::as_object);
        let spot_num = |key: &str, default: u32| -> u32 {
            spot_obj
                .and_then(|s| s.get(key))
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(default)
        };
        Some(
            Self {
                id: id.to_owned(),
                name: name.to_owned(),
                back,
                tint,
                cover: num("cover", 50),
                blur: num("blur", 18),
                vivid: num("vivid", 120),
                edge: num("edge", 40),
                shine: num("shine", 18),
                line,
                pen: num("pen", 1),
                corner,
                round: num("round", 28),
                snow: flag("snow"),
                tree: flag("tree"),
                ribbon: flag("ribbon"),
                angel: flag("angel"),
                image,
                spot: Spot {
                    zoom: spot_num("zoom", 100),
                    across: spot_num("across", 50),
                    down: spot_num("down", 50),
                },
            }
            .tidy(),
        )
    }
}

/// Lightweight snapshot passed to the selector UI.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomTile {
    pub id: String,
    pub name: String,
    pub back: Back,
    pub tint: [u8; 3],
    pub cover: u32,
    pub line: [u8; 3],
    pub pen: u32,
    pub corner: Corner,
    pub snow: bool,
    pub tree: bool,
    pub ribbon: bool,
    pub angel: bool,
    pub has_image: bool,
}

impl From<&CustomTheme> for CustomTile {
    fn from(t: &CustomTheme) -> Self {
        Self {
            id: t.id.clone(),
            name: t.name.clone(),
            back: t.back,
            tint: t.tint,
            cover: t.cover,
            line: t.line,
            pen: t.pen,
            corner: t.corner,
            snow: t.snow,
            tree: t.tree,
            ribbon: t.ribbon,
            angel: t.angel,
            has_image: t.image.is_some(),
        }
    }
}

pub struct CustomStore {
    pub dir: PathBuf,
    pub themes: Vec<CustomTheme>,
    pub trouble: Option<String>,
    /// The image the island is showing, which is not deleted.
    pub live: Option<String>,
    /// Not all of the file was understood, so it is copied before a save.
    damaged: bool,
    /// The file could not be read, so it is never written over.
    unreadable: bool,
}

impl CustomStore {
    pub fn default_dir() -> PathBuf {
        Config::path().with_file_name("custom-themes")
    }

    pub fn load() -> Self {
        Self::load_from(Self::default_dir())
    }

    pub fn load_from(dir: PathBuf) -> Self {
        let mut store = Self {
            dir,
            themes: vec![],
            trouble: None,
            live: None,
            damaged: false,
            unreadable: false,
        };
        let path = store.index_path();
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return store,
            Err(e) => {
                store.unreadable = true;
                store.trouble = Some(fill(tr("Could not read custom themes: {e}"), &[("e", &e)]));
                return store;
            }
        };
        let body = text.trim_start_matches('\u{feff}');
        let Ok(parsed) = serde_json::from_str::<Value>(body) else {
            store.damaged = true;
            store.trouble = Some(tr("Custom themes file is damaged. A copy is kept when you save").into());
            return store;
        };
        let Some(entries) = parsed.get("themes").and_then(Value::as_array) else {
            store.damaged = true;
            store.trouble = Some(tr("Custom themes file is damaged. A copy is kept when you save").into());
            return store;
        };
        let mut skipped = 0usize;
        let mut seen_ids = std::collections::HashSet::new();
        for entry in entries {
            let Some(mut theme) = CustomTheme::from_json(entry) else {
                skipped += 1;
                continue;
            };
            if !seen_ids.insert(theme.id.clone()) {
                // Duplicate ID detected: assign a new unique ID so both entries survive.
                let new_id = generate_id(&seen_ids);
                theme.id = new_id.clone();
                seen_ids.insert(new_id);
            }
            store.themes.push(theme);
        }
        if skipped > 0 {
            store.damaged = true;
            store.trouble = Some(tr("Some custom themes could not be read. A copy of the file is kept when you save").into());
        }
        store
    }

    pub fn index_path(&self) -> PathBuf {
        self.dir.join("themes.json")
    }

    pub fn images_dir(&self) -> PathBuf {
        self.dir.join("images")
    }

    pub fn previews_dir(&self) -> PathBuf {
        self.dir.join("previews")
    }

    pub fn image_path(&self, filename: &str) -> Option<PathBuf> {
        let clean = sanitize_image_name(filename)?;
        let path = self.images_dir().join(clean);
        path.is_file().then_some(path)
    }

    pub fn get(&self, id: &str) -> Option<&CustomTheme> {
        self.themes.iter().find(|t| t.id == id)
    }

    pub fn tiles(&self) -> Vec<CustomTile> {
        self.themes.iter().map(CustomTile::from).collect()
    }

    pub fn next_id(&self) -> String {
        let existing: std::collections::HashSet<String> =
            self.themes.iter().map(|t| t.id.clone()).collect();
        generate_id(&existing)
    }

    pub fn save(&mut self) -> Result<(), String> {
        let failed = |e: &dyn std::fmt::Display| fill(tr("Could not save custom themes: {e}"), &[("e", &e)]);
        if self.unreadable {
            return Err(failed(&tr("the file could not be read")));
        }
        fs::create_dir_all(&self.dir).map_err(|e| failed(&e))?;
        if self.damaged {
            let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
            let copy = self.dir.join(format!("themes.json.damaged-{stamp}"));
            fs::copy(self.index_path(), copy).map_err(|e| failed(&e))?;
            self.damaged = false;
        }
        let mut root = Map::new();
        root.insert("version".into(), json!(1));
        root.insert(
            "themes".into(),
            Value::Array(self.themes.iter().map(CustomTheme::to_json).collect()),
        );
        let bytes = serde_json::to_string_pretty(&Value::Object(root))
            .map_err(|e| failed(&e))?
            + "\n";
        let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = self
            .dir
            .join(format!("themes.json.{}.{seq}.tmp", std::process::id()));
        let wrote = (|| -> std::io::Result<()> {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(bytes.as_bytes())?;
            file.sync_all()
        })();
        if let Err(e) = wrote {
            let _ = fs::remove_file(&tmp);
            let msg = failed(&e);
            self.trouble = Some(msg.clone());
            return Err(msg);
        }
        let target = self.index_path();
        if let Err(e) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            let msg = failed(&e);
            self.trouble = Some(msg.clone());
            return Err(msg);
        }
        self.trouble = None;
        Ok(())
    }

    pub fn upsert(&mut self, mut theme: CustomTheme) -> Result<String, String> {
        if theme.id.trim().is_empty() {
            theme.id = self.next_id();
        }
        theme = theme.tidy();
        let id = theme.id.clone();
        if let Some(existing) = self.themes.iter_mut().find(|t| t.id == id) {
            let old = std::mem::replace(existing, theme);
            if let Err(err) = self.save() {
                if let Some(back) = self.themes.iter_mut().find(|t| t.id == id) {
                    *back = old;
                }
                return Err(err);
            }
            if let Some(old) = old.image {
                self.remove_image_if_unused(&old);
            }
        } else {
            self.themes.push(theme);
            if let Err(err) = self.save() {
                self.themes.retain(|t| t.id != id);
                return Err(err);
            }
        }
        Ok(id)
    }

    pub fn rename(&mut self, id: &str, new_name: &str) -> Result<(), String> {
        let clean = self.validate_name(new_name, Some(id))?;
        let idx = self
            .themes
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| tr("Custom theme was not found").to_owned())?;
        let old = self.themes[idx].name.clone();
        self.themes[idx].name = clean;
        if let Err(err) = self.save() {
            self.themes[idx].name = old;
            return Err(err);
        }
        Ok(())
    }

    /// Validates a user-entered custom theme name: non-empty and unique
    /// (case-insensitive) across all themes except `ignore_id`.
    pub fn validate_name(&self, raw: &str, ignore_id: Option<&str>) -> Result<String, String> {
        let trimmed: String = raw
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_NAME)
            .collect();
        if trimmed.is_empty() {
            return Err(tr("Theme name cannot be empty").into());
        }
        let lower = trimmed.to_ascii_lowercase();
        let taken = self.themes.iter().any(|t| {
            Some(t.id.as_str()) != ignore_id && t.name.to_ascii_lowercase() == lower
        });
        if taken {
            return Err(fill(tr("A theme named \"{name}\" already exists"), &[("name", &trimmed)]));
        }
        Ok(trimmed)
    }

    pub fn duplicate(&mut self, id: &str) -> Result<String, String> {
        let original = self
            .get(id)
            .cloned()
            .ok_or_else(|| tr("Custom theme was not found").to_owned())?;
        let new_id = self.next_id();
        let copy_name = tidy_name(&fill(tr("{name} Copy"), &[("name", &original.name)]));
        let mut copy = original;
        copy.id = new_id.clone();
        copy.name = copy_name;
        self.themes.push(copy);
        if let Err(err) = self.save() {
            self.themes.retain(|t| t.id != new_id);
            return Err(err);
        }
        Ok(new_id)
    }

    /// Deletes a custom theme by stable ID and cleans up its image only when no
    /// other theme references it.
    pub fn delete(&mut self, id: &str) -> Result<CustomTheme, String> {
        let idx = self
            .themes
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| tr("Custom theme was not found").to_owned())?;
        let removed = self.themes.remove(idx);
        if let Err(err) = self.save() {
            self.themes.insert(idx, removed);
            return Err(err);
        }
        if let Some(image) = &removed.image {
            self.remove_image_if_unused(image);
        }
        Ok(removed)
    }

    /// Copies a validated image into `custom-themes/images/` under a unique
    /// filename so the theme never depends on the original path.
    pub fn import_image(&self, source: &Path) -> Result<String, String> {
        let images = self.images_dir();
        fs::create_dir_all(&images)
            .map_err(|e| fill(tr("Could not copy image: {e}"), &[("e", &e)]))?;
        let ext = source
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "ico"))
            .unwrap_or_else(|| "img".into());
        let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let filename = format!("img-{stamp}-{}-{seq}.{ext}", std::process::id());
        let dest = images.join(&filename);
        fs::copy(source, &dest).map_err(|e| fill(tr("Could not copy image: {e}"), &[("e", &e)]))?;
        Ok(filename)
    }

    /// Like `import_image`, for a picture that comes with the program.
    fn import_bytes(&self, bytes: &[u8]) -> std::io::Result<String> {
        let images = self.images_dir();
        fs::create_dir_all(&images)?;
        let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
        let filename = format!("img-{stamp}-{}-{seq}.img", std::process::id());
        fs::write(images.join(&filename), bytes)?;
        Ok(filename)
    }

    /// The first "Custom n" that no theme has.
    pub fn free_name(&self) -> String {
        let mut n = self.themes.len() + 1;
        loop {
            let name = fill(tr("Custom {n}"), &[("n", &n)]);
            if self.validate_name(&name, None).is_ok() {
                return name;
            }
            n += 1;
        }
    }

    pub fn is_image_referenced(&self, filename: &str) -> bool {
        self.themes
            .iter()
            .any(|t| t.image.as_deref() == Some(filename))
    }

    pub fn remove_image_if_unused(&self, filename: &str) {
        let Some(clean) = sanitize_image_name(filename) else {
            return;
        };
        if self.is_image_referenced(&clean) || self.live.as_deref() == Some(clean.as_str()) {
            return;
        }
        let images = self.images_dir();
        let candidate = images.join(&clean);
        // Strictly refuse to delete anything outside custom-themes/images/.
        if candidate.parent() == Some(images.as_path()) {
            let _ = fs::remove_file(candidate);
        }
    }

    /// Deletes imported images that no theme uses, such as those of a draft
    /// that was never saved. Not while a damaged file may still name them.
    pub fn sweep(&self) {
        let damaged_copy = fs::read_dir(&self.dir).is_ok_and(|all| {
            all.flatten().any(|f| f.file_name().to_string_lossy().starts_with("themes.json.damaged-"))
        });
        if self.damaged || self.unreadable || damaged_copy {
            return;
        }
        let Ok(entries) = fs::read_dir(self.images_dir()) else {
            return;
        };
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if name.starts_with("img-") {
                    self.remove_image_if_unused(name);
                }
            }
        }
    }
}

fn generate_id(existing: &std::collections::HashSet<String>) -> String {
    loop {
        let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        let candidate = format!("ct-{stamp}-{}-{seq}", std::process::id());
        if !existing.contains(&candidate) {
            return candidate;
        }
    }
}

/// The custom theme image that the island shows.
pub fn lent_image(theme: &Theme) -> Option<String> {
    let path = theme.pictures[LENT].as_deref().filter(|_| theme.lent)?;
    Some(Path::new(path).file_name()?.to_string_lossy().into_owned())
}

pub fn tidy_name(raw: &str) -> String {
    let trimmed: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    if trimmed.is_empty() {
        "Untitled Theme".into()
    } else {
        trimmed
    }
}

fn sanitize_image_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(['/', '\\']) {
        return None;
    }
    let mut comps = Path::new(trimmed).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(name)), None) => Some(name.to_string_lossy().into_owned()),
        _ => None,
    }
}

fn back_to_str(back: Back) -> &'static str {
    match back {
        Back::Solid => "solid",
        Back::Glass => "glass",
        Back::Picture => "picture",
    }
}

fn back_from_str(s: &str) -> Option<Back> {
    match s {
        "solid" => Some(Back::Solid),
        "glass" => Some(Back::Glass),
        "picture" => Some(Back::Picture),
        _ => None,
    }
}

pub fn corner_to_str(corner: Corner) -> &'static str {
    match corner {
        Corner::Round => "round",
        Corner::Cut => "cut",
        Corner::Slash => "slash",
        Corner::Backslash => "backslash",
        Corner::Sharp => "sharp",
        Corner::Hex => "hex",
        Corner::Bracket => "bracket",
    }
}

pub fn corner_from_str(s: &str) -> Option<Corner> {
    match s {
        "round" => Some(Corner::Round),
        "cut" => Some(Corner::Cut),
        "slash" => Some(Corner::Slash),
        "backslash" => Some(Corner::Backslash),
        "sharp" => Some(Corner::Sharp),
        "hex" => Some(Corner::Hex),
        "bracket" => Some(Corner::Bracket),
        _ => None,
    }
}

pub fn corner_label(corner: Corner) -> &'static str {
    match corner {
        Corner::Round => "Pill",
        Corner::Cut => "Cut-corner",
        Corner::Slash => "Angular",
        Corner::Backslash => "Backslash",
        Corner::Sharp => "Sharp",
        Corner::Hex => "Hex",
        Corner::Bracket => "Bracket",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store_dir(label: &str) -> PathBuf {
        let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "skylight-custom-{label}-{}-{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn round_trip_create_edit_rename_duplicate_delete_and_reload() {
        let dir = temp_store_dir("crud");
        let mut store = CustomStore::load_from(dir.clone());
        assert!(store.themes.is_empty());

        let mut theme = CustomTheme::new(store.next_id(), "  Ocean Glass  ".into());
        theme.back = Back::Glass;
        theme.corner = Corner::Backslash;
        theme.round = 22;
        theme.ribbon = true;
        let id = store.upsert(theme.clone()).unwrap();
        assert_eq!(store.get(&id).unwrap().name, "Ocean Glass");

        // Rename preserves stable ID.
        store.rename(&id, "Deep Ocean").unwrap();
        assert_eq!(store.get(&id).unwrap().id, id);
        assert_eq!(store.get(&id).unwrap().name, "Deep Ocean");

        // Edit updates existing theme instead of duplicating.
        let mut edited = store.get(&id).unwrap().clone();
        edited.corner = Corner::Sharp;
        edited.angel = true;
        store.upsert(edited).unwrap();
        assert_eq!(store.themes.len(), 1);
        assert_eq!(store.get(&id).unwrap().corner, Corner::Sharp);
        assert!(store.get(&id).unwrap().angel);

        // Duplicate creates an independent ID and configuration.
        let copy_id = store.duplicate(&id).unwrap();
        assert_ne!(copy_id, id);
        assert_eq!(store.themes.len(), 2);
        assert_eq!(store.get(&copy_id).unwrap().name, "Deep Ocean Copy");

        // Reload from disk preserves both themes.
        let reloaded = CustomStore::load_from(dir.clone());
        assert_eq!(reloaded.themes.len(), 2);
        assert_eq!(reloaded.get(&id).unwrap().name, "Deep Ocean");
        assert_eq!(reloaded.get(&copy_id).unwrap().corner, Corner::Sharp);

        // Delete only removes the requested theme.
        let mut store = reloaded;
        store.delete(&id).unwrap();
        assert_eq!(store.themes.len(), 1);
        assert!(store.get(&id).is_none());
        assert!(store.get(&copy_id).is_some());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn shared_image_is_kept_until_last_referencing_theme_is_deleted() {
        let dir = temp_store_dir("images");
        let src = dir.join("source.png");
        fs::write(&src, b"fake-image-bytes").unwrap();

        let mut store = CustomStore::load_from(dir.join("custom-themes"));
        let filename = store.import_image(&src).unwrap();
        assert!(store.image_path(&filename).is_some());

        // Deleting the original source file must not affect the imported copy.
        fs::remove_file(&src).unwrap();
        assert!(store.image_path(&filename).is_some());

        let mut t1 = CustomTheme::new(store.next_id(), "One".into());
        t1.back = Back::Picture;
        t1.image = Some(filename.clone());
        let id1 = store.upsert(t1).unwrap();
        let id2 = store.duplicate(&id1).unwrap();

        // Deleting one theme must NOT delete the image still referenced by the duplicate.
        store.delete(&id1).unwrap();
        assert!(store.image_path(&filename).is_some());

        // Deleting the last theme referencing it removes the managed copy.
        store.delete(&id2).unwrap();
        assert!(store.image_path(&filename).is_none());

        // Path traversal names are strictly rejected.
        assert!(store.image_path("../settings.txt").is_none());
        assert!(store.image_path("a/b.png").is_none());
        assert!(store.image_path("..\\evil.png").is_none());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recovers_from_malformed_entries_and_duplicate_ids() {
        let dir = temp_store_dir("recover");
        let raw = json!({
            "version": 1,
            "themes": [
                {
                    "id": "dup-id",
                    "name": "First",
                    "back": "solid",
                    "tint": "#102030",
                    "line": "#ffffff",
                    "corner": "cut",
                    "round": 999,
                    "blur": 999
                },
                { "broken": true },
                {
                    "id": "dup-id",
                    "name": "Second",
                    "back": "glass",
                    "tint": "#201030",
                    "line": "#ffaa00",
                    "corner": "backslash"
                }
            ]
        });
        fs::write(dir.join("themes.json"), serde_json::to_string_pretty(&raw).unwrap()).unwrap();

        let store = CustomStore::load_from(dir.clone());
        assert_eq!(store.themes.len(), 2);
        assert_ne!(store.themes[0].id, store.themes[1].id);
        assert_eq!(store.themes[0].round, ROUND.1);
        assert_eq!(store.themes[0].blur, BLUR.1);
        assert_eq!(store.themes[1].corner, Corner::Backslash);
        assert!(store.trouble.is_some());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_image_and_malformed_top_level_json_fail_gracefully() {
        let dir = temp_store_dir("broken");
        fs::write(dir.join("themes.json"), "{ not json").unwrap();
        let store = CustomStore::load_from(dir.clone());
        assert!(store.themes.is_empty());
        assert!(store.trouble.is_some());

        let t = CustomTheme {
            image: Some("missing.png".into()),
            back: Back::Picture,
            ..CustomTheme::new("id-1".into(), "Ghost".into())
        };
        let theme = t.to_theme(&store, &Theme::default());
        assert_eq!(theme.pictures[LENT], None);
        assert_eq!(theme.art(), None);

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cleanup_never_touches_files_outside_images_dir() {
        let base = temp_store_dir("cleanup");
        let store_dir = base.join("custom-themes");
        let store = CustomStore::load_from(store_dir.clone());
        fs::create_dir_all(store.images_dir()).unwrap();
        let outside = base.join("settings.txt");
        let orphan = store.images_dir().join("img-orphan.png");
        fs::write(&outside, "keep").unwrap();
        fs::write(&orphan, "remove").unwrap();

        store.sweep();
        assert!(outside.exists());
        assert!(!orphan.exists());

        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn storage_failure_returns_error_without_modifying_library() {
        let dir = temp_store_dir("readonly");
        let file_blocker = dir.join("themes.json");
        // Put a directory where themes.json must be renamed so save fails cleanly.
        fs::create_dir_all(&file_blocker).unwrap();
        let mut store = CustomStore::load_from(dir.clone());
        let t = CustomTheme::new("id-fail".into(), "Fail".into());
        assert!(store.upsert(t).is_err());
        assert!(store.themes.is_empty());
        assert!(store.trouble.is_some());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_custom_theme_leaves_the_users_pictures_alone() {
        let store = CustomStore::load_from(temp_store_dir("own"));
        let mut base = Theme::default();
        base.pictures[0] = Some("mine.png".into());
        base.pictures[1] = Some("kit.png".into());
        let mut theme = CustomTheme::new("id".into(), "Plain".into()).to_theme(&store, &base);
        assert_eq!(theme.pictures, base.pictures);
        assert!(theme.lent);
        theme.apply(9);
        assert_eq!((theme.lent, theme.art()), (false, Some(crate::theme::Art::File("mine.png".into()))));
    }

    #[test]
    fn a_damaged_file_is_copied_before_it_is_written_over() {
        let dir = temp_store_dir("damaged");
        fs::write(dir.join("themes.json"), "{ not json").unwrap();
        let mut store = CustomStore::load_from(dir.clone());
        store.upsert(CustomTheme::new("id".into(), "New".into())).unwrap();
        let copy = fs::read_dir(&dir).unwrap().flatten()
            .find(|f| f.file_name().to_string_lossy().starts_with("themes.json.damaged-")).unwrap();
        assert_eq!(fs::read_to_string(copy.path()).unwrap(), "{ not json");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_theme_starts_from_the_current_look() {
        let dir = temp_store_dir("current");
        let mut store = CustomStore::load_from(dir.clone());
        let mut now = Theme::default();
        now.apply(11);
        let made = CustomTheme::from_theme("id".into(), store.free_name(), &now, &store);
        assert_eq!((made.back, made.tint, made.line, made.corner), (Back::Picture, now.tint, now.line, now.corner));
        assert!(store.image_path(made.image.as_deref().unwrap()).is_some());
        assert_eq!(made.spot, now.spot());
        // A name that is taken is passed over.
        store.upsert(CustomTheme::new("other".into(), "Custom 2".into())).unwrap();
        assert_eq!(store.free_name(), "Custom 3");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn name_validation_rejects_empty_and_duplicate_names() {
        let dir = temp_store_dir("names");
        let mut store = CustomStore::load_from(dir.clone());
        let t1 = CustomTheme::new("id-1".into(), "Ocean".into());
        let t2 = CustomTheme::new("id-2".into(), "Sunset".into());
        store.upsert(t1).unwrap();
        store.upsert(t2).unwrap();

        assert!(store.validate_name("", None).is_err());
        assert!(store.validate_name("   ", Some("id-1")).is_err());
        assert!(store.validate_name("ocean", Some("id-2")).is_err());
        assert!(store.validate_name("Ocean", Some("id-1")).is_ok());
        assert!(store.rename("id-2", "OCEAN").is_err());
        assert!(store.rename("id-2", "Dusk").is_ok());
        assert_eq!(store.get("id-2").unwrap().name, "Dusk");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn hex_bracket_shapes_and_gif_image_persist_across_reload() {
        let base = temp_store_dir("shapes-img");
        fs::create_dir_all(&base).unwrap();
        let gif_src = base.join("anim.gif");
        fs::write(&gif_src, b"GIF89a-test-bytes").unwrap();

        let mut store = CustomStore::load_from(base.join("store"));
        let imported = store.import_image(&gif_src).unwrap();
        assert!(imported.ends_with(".gif"), "expected .gif copy, got {imported}");
        fs::remove_file(&gif_src).unwrap();

        let mut hex_theme = CustomTheme::new("id-hex".into(), "Hexagon".into());
        hex_theme.corner = Corner::Hex;
        hex_theme.back = Back::Picture;
        hex_theme.image = Some(imported.clone());
        hex_theme.spot = Spot { zoom: 175, across: 25, down: 75 };
        store.upsert(hex_theme).unwrap();

        let mut bracket_theme = CustomTheme::new("id-brk".into(), "Brackets".into());
        bracket_theme.corner = Corner::Bracket;
        store.upsert(bracket_theme).unwrap();

        let reloaded = CustomStore::load_from(base.join("store"));
        let got_hex = reloaded.get("id-hex").unwrap();
        assert_eq!(got_hex.corner, Corner::Hex);
        assert_eq!(got_hex.image.as_deref(), Some(imported.as_str()));
        assert_eq!(got_hex.spot, Spot { zoom: 175, across: 25, down: 75 });
        assert!(reloaded.image_path(&imported).is_some());
        assert_eq!(reloaded.get("id-brk").unwrap().corner, Corner::Bracket);

        fs::remove_dir_all(&base).unwrap();
    }
}
