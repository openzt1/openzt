//! Pure-Rust parser for determinism player-action scripts (`openzt/resources/test/sim_scripts/`).
//!
//! Kept free of game/detour dependencies and compiled under `#[cfg(any(test, feature = "reimplementation-tests"))]`
//! so `./openzt.bat test` always runs its unit tests without needing `reimplementation-tests`.

use std::{fmt, fs, path::Path};

/// Win32 `MessageBox` return codes used by `BFUIMgr::confirmDialog` (`0x004ff63c`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogAnswer {
    Ok,
    Cancel,
    Yes,
    No,
    Code(u32),
}

impl DialogAnswer {
    pub(crate) fn parse(token: &str) -> Result<Self, String> {
        match token.to_ascii_lowercase().as_str() {
            "ok" => Ok(Self::Ok),
            "cancel" => Ok(Self::Cancel),
            "yes" => Ok(Self::Yes),
            "no" => Ok(Self::No),
            other => other
                .parse::<u32>()
                .map(Self::Code)
                .map_err(|_| format!("invalid dialog answer '{token}' (expected ok/cancel/yes/no or u32)")),
        }
    }

    pub(crate) fn code(self) -> u32 {
        match self {
            Self::Ok => 1,
            Self::Cancel => 2,
            Self::Yes => 6,
            Self::No => 7,
            Self::Code(c) => c,
        }
    }
}

impl fmt::Display for DialogAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ok => f.write_str("ok"),
            Self::Cancel => f.write_str("cancel"),
            Self::Yes => f.write_str("yes"),
            Self::No => f.write_str("no"),
            Self::Code(c) => write!(f, "{c}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Expect {
    Ok,
    Refused,
    Any,
}

impl Expect {
    pub(crate) fn parse(token: &str) -> Result<Self, String> {
        match token.to_ascii_lowercase().as_str() {
            "ok" => Ok(Self::Ok),
            "refused" => Ok(Self::Refused),
            "any" => Ok(Self::Any),
            _ => Err(format!("invalid expect value '{token}' (expected ok/refused/any)")),
        }
    }

    pub(crate) fn matches(self, result: &str) -> bool {
        match self {
            Self::Ok => result == "ok",
            Self::Refused => result == "refused",
            Self::Any => matches!(result, "ok" | "refused" | "unresolved"),
        }
    }
}

impl fmt::Display for Expect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ok => f.write_str("ok"),
            Self::Refused => f.write_str("refused"),
            Self::Any => f.write_str("any"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeDir {
    North,
    East,
    South,
    West,
}

impl EdgeDir {
    pub(crate) fn parse(token: &str) -> Result<Self, String> {
        match token.to_ascii_lowercase().as_str() {
            "n" | "north" => Ok(Self::North),
            "e" | "east" => Ok(Self::East),
            "s" | "south" => Ok(Self::South),
            "w" | "west" => Ok(Self::West),
            _ => Err(format!("invalid edge direction '{token}' (expected n/e/s/w)")),
        }
    }

    /// Vanilla `EDirection` value (`0=N, 2=E, 4=S, 6=W`).
    #[allow(dead_code)]
    pub(crate) fn direction(self) -> u32 {
        match self {
            Self::North => 0,
            Self::East => 2,
            Self::South => 4,
            Self::West => 6,
        }
    }

    /// Sub-tile `(x, y)` in `[0..64)` that `ZTMapView::setEntityPosition` snaps to this edge.
    #[allow(dead_code)]
    pub(crate) fn sub_tile_pos(self) -> (i32, i32) {
        match self {
            Self::North => (32, 8),
            Self::East => (56, 32),
            Self::South => (32, 56),
            Self::West => (8, 32),
        }
    }

    /// Neighbor tile delta `(dx, dy)` and opposite edge direction index `(0..4)` for shared borders.
    #[allow(dead_code)]
    pub(crate) fn neighbor_opposite(self) -> (i32, i32, u32) {
        match self {
            Self::North => (0, -1, 4),
            Self::East => (1, 0, 6),
            Self::South => (0, 1, 0),
            Self::West => (-1, 0, 2),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EntitySelector {
    /// N-th live entity matching `type_spec` in ascending entity-ID order (negative counts from the end).
    NthOfType { type_spec: String, index: i32 },
    /// First live entity (by entity ID) on tile `(tx, ty)`, optionally filtered by `type_spec`.
    AtTile { tx: i32, ty: i32, type_spec: Option<String> },
    /// Fence (or gate) on tile `(tx, ty)` along `edge` (falls back to neighbor tile's opposite edge).
    FenceAt { tx: i32, ty: i32, edge: EdgeDir },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BulldozeTarget {
    Entity(EntitySelector),
    Rect { x1: i32, y1: i32, x2: i32, y2: i32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SearchAnchor {
    Tile(i32, i32),
    Entrance,
    Entity(EntitySelector),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlaceTarget {
    At(i32, i32),
    Near { anchor: SearchAnchor, radius: i32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnassignTarget {
    All,
    Habitat(PlaceTarget),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TerrainTarget {
    At(i32, i32),
    AtEntity(EntitySelector),
    Stroke { from: (i32, i32), to: (i32, i32) },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TerraformOp {
    Raise,
    Lower,
    Flatten,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TerraformStyle {
    Smooth,
    Cliff,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TankSalinity {
    Fresh,
    Salt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShowFrequency {
    Never,
    Infrequent,
    Frequent,
    Continuous,
}

impl ShowFrequency {
    #[allow(dead_code)]
    pub(crate) fn index(self) -> i32 {
        match self {
            Self::Never => 0,
            Self::Infrequent => 1,
            Self::Frequent => 2,
            Self::Continuous => 3,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::Infrequent => "infrequent",
            Self::Frequent => "frequent",
            Self::Continuous => "continuous",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ShowAdmissionOp {
    Inc,
    Dec,
    Set(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ShowTrickOp {
    Add(i32),
    Remove(i32),
    Up(i32),
    Down(i32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum AdmissionOp {
    Inc,
    Dec,
    Set(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarketingOp {
    Inc,
    Dec,
    Set(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FundingOp {
    Inc,
    Dec,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResearchCategoryTarget {
    Index(usize),
    All,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RenameTarget {
    Entity(EntitySelector),
    Habitat(i32, i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReloadMode {
    Normal,
    BadHeader,
    BadVersion,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ActionKind {
    Cash(f32),
    Place { type_spec: String, rotation: Option<u32>, target: PlaceTarget },
    Remove { selector: EntitySelector },
    Move { selector: EntitySelector, target: PlaceTarget },
    CancelMove { selector: EntitySelector, preview_tile: Option<(i32, i32)> },
    AssignHabitat { selector: EntitySelector, target: PlaceTarget },
    UnassignHabitat { selector: EntitySelector, target: UnassignTarget },
    Bulldoze { target: BulldozeTarget },
    Drag {
        type_spec: String,
        from: (i32, i32),
        from_edge: Option<EdgeDir>,
        to: (i32, i32),
        to_edge: Option<EdgeDir>,
    },
    MoveGate { selector: EntitySelector },
    SetPrice { selector: EntitySelector, price: f32 },
    Paint {
        terrain: String,
        brush: u32,
        target: TerrainTarget,
        cancel: bool,
    },
    Terraform {
        op: TerraformOp,
        style: TerraformStyle,
        brush: u32,
        steps: u32,
        target: TerrainTarget,
        cancel: bool,
    },
    TankFill { salinity: TankSalinity, tx: i32, ty: i32 },
    TankDrain { tx: i32, ty: i32 },
    TankHeight { delta: i32, tx: i32, ty: i32 },
    TankBase { delta: i32, tx: i32, ty: i32 },
    TankDragHeight { selector: EntitySelector, delta: i32 },
    ShowFrequency { frequency: ShowFrequency, tx: i32, ty: i32 },
    ShowAdmission { op: ShowAdmissionOp, species: String, tx: i32, ty: i32 },
    ShowTrick { op: ShowTrickOp, species: String, tx: i32, ty: i32 },
    Admission { op: AdmissionOp },
    Marketing { op: MarketingOp },
    ResearchFunding { branch: String, op: FundingOp },
    ResearchCategory { branch: String, category: ResearchCategoryTarget, enabled: bool },
    Rename { target: RenameTarget, name: String },
    Upgrade { selector: EntitySelector, index: u32 },
    Undo,
    /// Adds a fence without the placement check, for a layout no player action can build.
    ForceFence { type_spec: String, tx: i32, ty: i32, edge: EdgeDir },
    /// Puts an entity at the centre of a tile without the check a player's move makes.
    ForceMove { selector: EntitySelector, tx: i32, ty: i32 },
    /// The "new game" path of the scenario and freeform screens; a `cash` below zero leaves the scenario's own.
    StartScenario { path: String, cash: i32 },
    ForceResearch,
    /// Selects or puts away the terraform tool, for what a player does with it selected.
    TerraformMode { on: bool },
    /// Serves a file beside the script as the game resource `resource`.
    AddResource { resource: String, file: std::path::PathBuf },
    /// Reads the cheat-name table from the `skeepr*.cfg` resources again, which vanilla only does at boot.
    InitCheats,
    /// `[AI] useAttractionAttractiveness` of `zoo.ini`, which the game only reads at boot.
    AttractionAttractiveness { on: bool },
    Reload { mode: ReloadMode },
    /// Loads a saved zoo that is a game resource, such as one inside a `.ztd` archive. `rename` replaces a type name
    /// the zoo holds that the game no longer has.
    LoadResourceZoo { resource: String, rename: Option<(String, String)> },
    Tolerance { command: String, argument: String },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScriptAction {
    pub(crate) line_no: usize,
    pub(crate) tick: u32,
    pub(crate) raw: String,
    pub(crate) kind: ActionKind,
    pub(crate) expect: Expect,
    pub(crate) dialogs: Vec<DialogAnswer>,
}

/// Scripted answers for modal `BFUIMgr::confirmDialog` prompts raised during `updateSim` on `tick`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TickDialog {
    pub(crate) line_no: usize,
    pub(crate) tick: u32,
    pub(crate) raw: String,
    pub(crate) answers: Vec<DialogAnswer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AutoDialog {
    Accept,
    Decline,
}

impl AutoDialog {
    pub(crate) fn parse(token: &str) -> Result<Self, String> {
        match token.to_ascii_lowercase().as_str() {
            "accept" => Ok(Self::Accept),
            "decline" => Ok(Self::Decline),
            _ => Err(format!("invalid auto_dialog policy '{token}' (expected accept/decline)")),
        }
    }

    /// Deterministic answer for a modal `BFUIMgr::confirmDialog` given its Win32 `style`
    /// (`0` = MB_OK, `1` = MB_OKCANCEL, `4` = MB_YESNO).
    #[allow(dead_code)]
    pub(crate) fn answer_for_style(self, style: u32) -> DialogAnswer {
        match (self, style) {
            (Self::Accept, 4) => DialogAnswer::Yes,
            (Self::Accept, _) => DialogAnswer::Ok,
            (Self::Decline, 4) => DialogAnswer::No,
            (Self::Decline, 1) => DialogAnswer::Cancel,
            (Self::Decline, _) => DialogAnswer::Ok,
        }
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct ScriptHeader {
    pub(crate) zoo: Option<String>,
    pub(crate) ticks: Option<u32>,
    pub(crate) dt: Option<u32>,
    pub(crate) save_every: Option<u32>,
    pub(crate) auto_dialog: Option<AutoDialog>,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct Script {
    pub(crate) header: ScriptHeader,
    pub(crate) actions: Vec<ScriptAction>,
    pub(crate) tick_dialogs: Vec<TickDialog>,
}

enum ParsedLine {
    Action(ScriptAction),
    TickDialog(TickDialog),
}

impl Script {
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("failed to read script {}: {e}", path.display()))?;
        let mut script = Self::parse(&text)?;
        for action in &mut script.actions {
            if let ActionKind::AddResource { file, .. } = &mut action.kind {
                *file = path.parent().unwrap_or(Path::new("")).join(&file);
            }
        }
        Ok(script)
    }

    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut header = ScriptHeader::default();
        let mut actions = Vec::new();
        let mut tick_dialogs = Vec::new();
        let mut seen_body = false;

        for (idx, raw_line) in text.lines().enumerate() {
            let line_no = idx + 1;
            let stripped = strip_comment(raw_line).trim();
            if stripped.is_empty() {
                continue;
            }
            if try_parse_header_line(stripped, &mut header, seen_body).map_err(|e| format!("line {line_no}: {e}"))? {
                continue;
            }
            seen_body = true;
            match parse_body_line(line_no, stripped).map_err(|e| format!("line {line_no}: {e}"))? {
                ParsedLine::Action(action) => actions.push(action),
                ParsedLine::TickDialog(dialog) => tick_dialogs.push(dialog),
            }
        }
        Ok(Self { header, actions, tick_dialogs })
    }

    pub(crate) fn actions_at(&self, tick: u32) -> impl Iterator<Item = &ScriptAction> {
        self.actions.iter().filter(move |a| a.tick == tick)
    }

    pub(crate) fn tick_dialogs_at(&self, tick: u32) -> Vec<&TickDialog> {
        self.tick_dialogs.iter().filter(|d| d.tick == tick).collect()
    }

    pub(crate) fn max_tick(&self) -> Option<u32> {
        self.actions.iter().map(|a| a.tick).chain(self.tick_dialogs.iter().map(|d| d.tick)).max()
    }

    pub(crate) fn validate_max_tick(&self, max_ticks: u32) -> Result<(), String> {
        if let Some(action) = self.actions.iter().find(|a| a.tick > max_ticks) {
            return Err(format!(
                "script line {} has action at tick {}, which is past run tick count ({max_ticks})",
                action.line_no, action.tick
            ));
        }
        if let Some(dialog) = self.tick_dialogs.iter().find(|d| d.tick > max_ticks) {
            return Err(format!(
                "script line {} has tick dialog at tick {}, which is past run tick count ({max_ticks})",
                dialog.line_no, dialog.tick
            ));
        }
        Ok(())
    }
}

fn try_parse_header_line(line: &str, header: &mut ScriptHeader, seen_body: bool) -> Result<bool, String> {
    let mut parts = line.splitn(2, char::is_whitespace);
    let key = parts.next().unwrap_or("").to_ascii_lowercase();
    let rest = parts.next().map(str::trim).unwrap_or("");
    let is_header = matches!(
        key.as_str(),
        "zoo" | "ticks" | "dt" | "save_every" | "save-every" | "auto_dialog" | "auto-dialog"
    );
    if !is_header {
        return Ok(false);
    }
    if seen_body {
        return Err(format!("header directive '{key}' must appear before any action lines"));
    }
    if rest.is_empty() {
        return Err(format!("missing value for header directive '{key}'"));
    }
    match key.as_str() {
        "zoo" => {
            if header.zoo.is_some() {
                return Err("duplicate header directive 'zoo'".to_string());
            }
            header.zoo = Some(rest.to_string());
        }
        "ticks" => {
            if header.ticks.is_some() {
                return Err("duplicate header directive 'ticks'".to_string());
            }
            let val = rest.parse::<u32>().map_err(|_| format!("invalid ticks value '{rest}'"))?;
            header.ticks = Some(val);
        }
        "dt" => {
            if header.dt.is_some() {
                return Err("duplicate header directive 'dt'".to_string());
            }
            let val = rest.parse::<u32>().map_err(|_| format!("invalid dt value '{rest}'"))?;
            if val == 0 {
                return Err("dt must be greater than 0".to_string());
            }
            header.dt = Some(val);
        }
        "save_every" | "save-every" => {
            if header.save_every.is_some() {
                return Err("duplicate header directive 'save_every'".to_string());
            }
            let val = rest.parse::<u32>().map_err(|_| format!("invalid save_every value '{rest}'"))?;
            if val == 0 {
                return Err("save_every must be greater than 0".to_string());
            }
            header.save_every = Some(val);
        }
        "auto_dialog" | "auto-dialog" => {
            if header.auto_dialog.is_some() {
                return Err("duplicate header directive 'auto_dialog'".to_string());
            }
            header.auto_dialog = Some(AutoDialog::parse(rest)?);
        }
        _ => unreachable!(),
    }
    Ok(true)
}

/// Cuts a line at its first `#` outside double quotes.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    let end = line.find(|c| {
        quoted ^= c == '"';
        c == '#' && !quoted
    });
    &line[..end.unwrap_or(line.len())]
}

fn parse_coords(token: &str) -> Result<(i32, i32), String> {
    let (x, y) = token.split_once(',').ok_or_else(|| format!("expected 'x,y' coordinates, got '{token}'"))?;
    let tx = x.parse::<i32>().map_err(|_| format!("invalid x coordinate in '{token}'"))?;
    let ty = y.parse::<i32>().map_err(|_| format!("invalid y coordinate in '{token}'"))?;
    Ok((tx, ty))
}

fn parse_dialog_list(token: &str) -> Result<Vec<DialogAnswer>, String> {
    let mut answers = Vec::new();
    for part in token.split(',') {
        answers.push(DialogAnswer::parse(part)?);
    }
    if answers.is_empty() {
        return Err("empty dialog answer list".to_string());
    }
    Ok(answers)
}

fn parse_options(tokens: &[&str], require_expect: bool) -> Result<(Expect, Vec<DialogAnswer>), String> {
    let mut expect: Option<Expect> = None;
    let mut dialogs: Vec<DialogAnswer> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        match tokens[i].to_ascii_lowercase().as_str() {
            "expect" => {
                let val = tokens.get(i + 1).ok_or("missing value after 'expect'")?;
                expect = Some(Expect::parse(val)?);
                i += 2;
            }
            "dialog" => {
                let val = tokens.get(i + 1).ok_or("missing value after 'dialog'")?;
                dialogs.extend(parse_dialog_list(val)?);
                i += 2;
            }
            other => return Err(format!("unexpected option '{other}'")),
        }
    }
    let expect = match expect {
        Some(e) => e,
        None if require_expect => return Err("missing required 'expect ok|refused|any'".to_string()),
        None => Expect::Ok,
    };
    Ok((expect, dialogs))
}

fn parse_entity_selector(tokens: &[&str]) -> Result<(EntitySelector, usize), String> {
    let first = *tokens.first().ok_or("missing entity selector")?;
    match first.to_ascii_lowercase().as_str() {
        "entity" => {
            let type_spec = (*tokens.get(1).ok_or("missing type after 'entity'")?).to_string();
            let idx_str = *tokens.get(2).ok_or("missing index after 'entity <type>'")?;
            let index = idx_str.parse::<i32>().map_err(|_| format!("invalid entity index '{idx_str}'"))?;
            Ok((EntitySelector::NthOfType { type_spec, index }, 3))
        }
        "at" => {
            let coord_tok = *tokens.get(1).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(coord_tok)?;
            if tokens.get(2).map(|s| s.eq_ignore_ascii_case("type")).unwrap_or(false) {
                let type_spec = (*tokens.get(3).ok_or("missing type after 'type'")?).to_string();
                Ok((EntitySelector::AtTile { tx, ty, type_spec: Some(type_spec) }, 4))
            } else {
                Ok((EntitySelector::AtTile { tx, ty, type_spec: None }, 2))
            }
        }
        "fence" => {
            let coord_tok = *tokens.get(1).ok_or("missing coordinates after 'fence'")?;
            let (tx, ty) = parse_coords(coord_tok)?;
            let edge_tok = *tokens.get(2).ok_or("missing edge direction after 'fence <x,y>'")?;
            let edge = EdgeDir::parse(edge_tok)?;
            Ok((EntitySelector::FenceAt { tx, ty, edge }, 3))
        }
        other => Err(format!(
            "invalid entity selector '{other}' (expected 'entity <type> <n>', 'at <x,y>', or 'fence <x,y> <n|e|s|w>')"
        )),
    }
}

fn parse_place_target(tokens: &[&str], allow_to: bool) -> Result<(PlaceTarget, usize), String> {
    let mode = tokens
        .first()
        .ok_or_else(|| {
            if allow_to {
                "missing target ('to', 'at', or 'near')".to_string()
            } else {
                "missing target ('at' or 'near')".to_string()
            }
        })?
        .to_ascii_lowercase();
    match mode.as_str() {
        "at" => {
            let coord_tok = *tokens.get(1).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(coord_tok)?;
            Ok((PlaceTarget::At(tx, ty), 2))
        }
        "to" if allow_to => {
            let coord_tok = *tokens.get(1).ok_or("missing coordinates after 'to'")?;
            let (tx, ty) = parse_coords(coord_tok)?;
            Ok((PlaceTarget::At(tx, ty), 2))
        }
        "near" => {
            let anchor_tok = *tokens.get(1).ok_or("missing anchor after 'near'")?;
            let (anchor, mut pos) = if anchor_tok.eq_ignore_ascii_case("entrance") {
                (SearchAnchor::Entrance, 2)
            } else if anchor_tok.eq_ignore_ascii_case("entity") {
                let (sel, consumed) = parse_entity_selector(&tokens[1..])?;
                (SearchAnchor::Entity(sel), 1 + consumed)
            } else {
                let (tx, ty) = parse_coords(anchor_tok)?;
                (SearchAnchor::Tile(tx, ty), 2)
            };
            let mut radius = 12i32;
            if tokens.get(pos).map(|s| s.eq_ignore_ascii_case("radius")).unwrap_or(false) {
                let r_str = *tokens.get(pos + 1).ok_or("missing value after 'radius'")?;
                radius = r_str.parse::<i32>().map_err(|_| format!("invalid radius '{r_str}'"))?;
                if radius < 0 {
                    return Err(format!("radius must be non-negative, got {radius}"));
                }
                pos += 2;
            }
            Ok((PlaceTarget::Near { anchor, radius }, pos))
        }
        other => Err(if allow_to {
            format!("invalid target '{other}' (expected 'to', 'at', or 'near')")
        } else {
            format!("invalid place target '{other}' (expected 'at' or 'near')")
        }),
    }
}

fn parse_terrain_target(tokens: &[&str], allow_stroke: bool) -> Result<(TerrainTarget, usize), String> {
    let mode = tokens
        .first()
        .ok_or_else(|| {
            if allow_stroke {
                "missing terrain target ('at' or 'from')".to_string()
            } else {
                "missing terrain target ('at')".to_string()
            }
        })?
        .to_ascii_lowercase();
    match mode.as_str() {
        "at" => {
            let next = *tokens.get(1).ok_or("missing coordinates or selector after 'at'")?;
            if next.eq_ignore_ascii_case("entity") || next.eq_ignore_ascii_case("fence") {
                let (sel, consumed) = parse_entity_selector(&tokens[1..])?;
                Ok((TerrainTarget::AtEntity(sel), 1 + consumed))
            } else {
                let (tx, ty) = parse_coords(next)?;
                Ok((TerrainTarget::At(tx, ty), 2))
            }
        }
        "from" if allow_stroke => {
            let c1 = *tokens.get(1).ok_or("missing start coordinates after 'from'")?;
            let from = parse_coords(c1)?;
            let to_kw = *tokens.get(2).ok_or("expected 'to' after 'from <x1,y1>'")?;
            if !to_kw.eq_ignore_ascii_case("to") {
                return Err(format!("expected 'to' in terrain stroke, got '{to_kw}'"));
            }
            let c2 = *tokens.get(3).ok_or("missing end coordinates after 'to'")?;
            let to = parse_coords(c2)?;
            Ok((TerrainTarget::Stroke { from, to }, 4))
        }
        other => Err(if allow_stroke {
            format!("invalid terrain target '{other}' (expected 'at' or 'from')")
        } else {
            format!("invalid terrain target '{other}' (expected 'at')")
        }),
    }
}

fn parse_brush_size(token: &str) -> Result<u32, String> {
    let brush = token
        .parse::<u32>()
        .map_err(|_| format!("invalid brush size '{token}' (expected 1..5)"))?;
    if !(1..=5).contains(&brush) {
        return Err(format!("brush size must be 1..5, got {brush}"));
    }
    Ok(brush)
}

fn tokenize_line(line: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
            continue;
        }
        if ch == '"' {
            chars.next();
            let mut tok = String::new();
            let mut closed = false;
            for c in chars.by_ref() {
                if c == '"' {
                    closed = true;
                    break;
                }
                tok.push(c);
            }
            if !closed {
                return Err("unterminated double-quoted string".to_string());
            }
            tokens.push(tok);
        } else {
            let mut tok = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                tok.push(c);
                chars.next();
            }
            tokens.push(tok);
        }
    }
    Ok(tokens)
}

fn parse_body_line(line_no: usize, line: &str) -> Result<ParsedLine, String> {
    let owned_tokens = tokenize_line(line)?;
    let tokens: Vec<&str> = owned_tokens.iter().map(String::as_str).collect();
    if tokens.len() < 2 {
        return Err("expected '<tick> <action> ...'".to_string());
    }
    let tick = tokens[0].parse::<u32>().map_err(|_| format!("invalid tick '{}'", tokens[0]))?;
    let verb = tokens[1].to_ascii_lowercase();
    let rest = &tokens[2..];

    if verb == "dialog" {
        if tick == 0 {
            return Err("tick dialog requires tick >= 1 (tick 0 does not step the simulation)".to_string());
        }
        if rest.len() != 1 {
            return Err("expected '<tick> dialog <answer>[,<answer>...]'".to_string());
        }
        let answers = parse_dialog_list(rest[0])?;
        return Ok(ParsedLine::TickDialog(TickDialog { line_no, tick, raw: line.to_string(), answers }));
    }

    let (kind, opt_start, require_expect) = match verb.as_str() {
        "cash" => {
            let amount_str = *rest.first().ok_or("missing amount for 'cash'")?;
            let amount = amount_str.parse::<f32>().map_err(|_| format!("invalid cash amount '{amount_str}'"))?;
            (ActionKind::Cash(amount), 1, false)
        }
        "place" => {
            let type_spec = (*rest.first().ok_or("missing entity type for 'place'")?).to_string();
            let mut pos = 1;
            let rotation = if rest.get(pos).map(|s| s.eq_ignore_ascii_case("rot")).unwrap_or(false) {
                let rot_str = *rest.get(pos + 1).ok_or("missing rotation value after 'rot'")?;
                let rot = rot_str
                    .parse::<u32>()
                    .map_err(|_| format!("invalid rotation '{rot_str}' (expected 0..3)"))?;
                if rot > 3 {
                    return Err(format!("rotation must be 0..3, got {rot}"));
                }
                pos += 2;
                Some(rot)
            } else {
                None
            };
            let (target, consumed) = parse_place_target(&rest[pos..], false)?;
            (ActionKind::Place { type_spec, rotation, target }, pos + consumed, true)
        }
        "remove" => {
            let (selector, consumed) = parse_entity_selector(rest)?;
            (ActionKind::Remove { selector }, consumed, true)
        }
        "move" => {
            let (selector, sel_consumed) = parse_entity_selector(rest)?;
            let (target, tgt_consumed) = parse_place_target(&rest[sel_consumed..], true)?;
            (ActionKind::Move { selector, target }, sel_consumed + tgt_consumed, true)
        }
        "cancel_move" => {
            let (selector, mut pos) = parse_entity_selector(rest)?;
            let preview_tile = if rest
                .get(pos)
                .map(|s| s.eq_ignore_ascii_case("to") || s.eq_ignore_ascii_case("at"))
                .unwrap_or(false)
            {
                let coord_tok = *rest.get(pos + 1).ok_or("missing coordinates after 'to'")?;
                pos += 2;
                Some(parse_coords(coord_tok)?)
            } else {
                None
            };
            (ActionKind::CancelMove { selector, preview_tile }, pos, true)
        }
        "assign_habitat" => {
            let (selector, sel_consumed) = parse_entity_selector(rest)?;
            let (target, tgt_consumed) = parse_place_target(&rest[sel_consumed..], false)?;
            (ActionKind::AssignHabitat { selector, target }, sel_consumed + tgt_consumed, true)
        }
        "unassign_habitat" => {
            let (selector, sel_consumed) = parse_entity_selector(rest)?;
            let (target, tgt_consumed) = if rest
                .get(sel_consumed)
                .map(|s| s.eq_ignore_ascii_case("all"))
                .unwrap_or(false)
            {
                (UnassignTarget::All, 1)
            } else {
                let (pt, n) = parse_place_target(&rest[sel_consumed..], false)?;
                (UnassignTarget::Habitat(pt), n)
            };
            (ActionKind::UnassignHabitat { selector, target }, sel_consumed + tgt_consumed, true)
        }
        "bulldoze" => {
            if rest.first().map(|s| s.eq_ignore_ascii_case("rect")).unwrap_or(false) {
                let c1 = *rest.get(1).ok_or("missing start coordinates after 'bulldoze rect'")?;
                let (x1, y1) = parse_coords(c1)?;
                let to_kw = *rest.get(2).ok_or("expected 'to' after 'bulldoze rect <x1,y1>'")?;
                if !to_kw.eq_ignore_ascii_case("to") {
                    return Err(format!("expected 'to' in 'bulldoze rect', got '{to_kw}'"));
                }
                let c2 = *rest.get(3).ok_or("missing end coordinates after 'to'")?;
                let (x2, y2) = parse_coords(c2)?;
                (ActionKind::Bulldoze { target: BulldozeTarget::Rect { x1, y1, x2, y2 } }, 4, true)
            } else {
                let (selector, consumed) = parse_entity_selector(rest)?;
                (ActionKind::Bulldoze { target: BulldozeTarget::Entity(selector) }, consumed, true)
            }
        }
        "drag" => {
            let type_spec = (*rest.first().ok_or("missing entity type for 'drag'")?).to_string();
            let from_kw = *rest.get(1).ok_or("expected 'from' after 'drag <type>'")?;
            if !from_kw.eq_ignore_ascii_case("from") {
                return Err(format!("expected 'from' in 'drag', got '{from_kw}'"));
            }
            let c1 = *rest.get(2).ok_or("missing start coordinates after 'from'")?;
            let from = parse_coords(c1)?;
            let mut pos = 3;
            let from_edge = if rest.get(pos).map(|s| s.eq_ignore_ascii_case("edge")).unwrap_or(false) {
                let e = *rest.get(pos + 1).ok_or("missing edge direction after 'edge'")?;
                pos += 2;
                Some(EdgeDir::parse(e)?)
            } else {
                None
            };
            let to_kw = *rest.get(pos).ok_or("expected 'to' in 'drag'")?;
            if !to_kw.eq_ignore_ascii_case("to") {
                return Err(format!("expected 'to' in 'drag', got '{to_kw}'"));
            }
            pos += 1;
            let c2 = *rest.get(pos).ok_or("missing end coordinates after 'to'")?;
            let to = parse_coords(c2)?;
            pos += 1;
            let to_edge = if rest.get(pos).map(|s| s.eq_ignore_ascii_case("edge")).unwrap_or(false) {
                let e = *rest.get(pos + 1).ok_or("missing edge direction after 'edge'")?;
                pos += 2;
                Some(EdgeDir::parse(e)?)
            } else {
                None
            };
            (ActionKind::Drag { type_spec, from, from_edge, to, to_edge }, pos, true)
        }
        "move_gate" => {
            let (selector, consumed) = parse_entity_selector(rest)?;
            (ActionKind::MoveGate { selector }, consumed, true)
        }
        "set_price" => {
            let (selector, sel_consumed) = parse_entity_selector(rest)?;
            let price_str = *rest.get(sel_consumed).ok_or("missing price amount for 'set_price'")?;
            let price = price_str.parse::<f32>().map_err(|_| format!("invalid price '{price_str}'"))?;
            (ActionKind::SetPrice { selector, price }, sel_consumed + 1, true)
        }
        "paint" => {
            let terrain = (*rest.first().ok_or("missing terrain type for 'paint'")?).to_string();
            let mut pos = 1;
            let mut brush = 1u32;
            if rest.get(pos).map(|s| s.eq_ignore_ascii_case("brush")).unwrap_or(false) {
                let b_str = *rest.get(pos + 1).ok_or("missing brush size after 'brush'")?;
                brush = parse_brush_size(b_str)?;
                pos += 2;
            }
            let (target, consumed) = parse_terrain_target(&rest[pos..], true)?;
            pos += consumed;
            let cancel = if rest.get(pos).map(|s| s.eq_ignore_ascii_case("cancel")).unwrap_or(false) {
                pos += 1;
                true
            } else {
                false
            };
            (ActionKind::Paint { terrain, brush, target, cancel }, pos, true)
        }
        "terraform" => {
            let op_tok = *rest.first().ok_or("missing terraform op ('raise', 'lower', or 'flatten')")?;
            let op = match op_tok.to_ascii_lowercase().as_str() {
                "raise" => TerraformOp::Raise,
                "lower" => TerraformOp::Lower,
                "flatten" => TerraformOp::Flatten,
                other => return Err(format!("invalid terraform op '{other}' (expected raise/lower/flatten)")),
            };
            let mut pos = 1;
            let mut style = TerraformStyle::Smooth;
            let mut brush = 1u32;
            let mut steps = 1u32;
            loop {
                let Some(tok) = rest.get(pos) else { break };
                if tok.eq_ignore_ascii_case("smooth") {
                    style = TerraformStyle::Smooth;
                    pos += 1;
                } else if tok.eq_ignore_ascii_case("cliff") {
                    style = TerraformStyle::Cliff;
                    pos += 1;
                } else if tok.eq_ignore_ascii_case("brush") {
                    let b_str = *rest.get(pos + 1).ok_or("missing brush size after 'brush'")?;
                    brush = parse_brush_size(b_str)?;
                    pos += 2;
                } else if tok.eq_ignore_ascii_case("steps") {
                    if op == TerraformOp::Flatten {
                        return Err("'steps' is only valid for 'raise' and 'lower'".to_string());
                    }
                    let s_str = *rest.get(pos + 1).ok_or("missing step count after 'steps'")?;
                    steps = s_str
                        .parse::<u32>()
                        .map_err(|_| format!("invalid step count '{s_str}' (expected 1..12)"))?;
                    if !(1..=12).contains(&steps) {
                        return Err(format!("steps must be 1..12, got {steps}"));
                    }
                    pos += 2;
                } else {
                    break;
                }
            }
            let allow_stroke = op == TerraformOp::Flatten;
            let (target, consumed) = parse_terrain_target(&rest[pos..], allow_stroke)?;
            pos += consumed;
            let cancel = if rest.get(pos).map(|s| s.eq_ignore_ascii_case("cancel")).unwrap_or(false) {
                pos += 1;
                true
            } else {
                false
            };
            (ActionKind::Terraform { op, style, brush, steps, target, cancel }, pos, true)
        }
        "tank_fill" => {
            let sal_tok = *rest.first().ok_or("missing salinity ('fresh' or 'salt') for 'tank_fill'")?;
            let salinity = match sal_tok.to_ascii_lowercase().as_str() {
                "fresh" => TankSalinity::Fresh,
                "salt" => TankSalinity::Salt,
                other => return Err(format!("invalid tank salinity '{other}' (expected fresh/salt)")),
            };
            let at_kw = *rest.get(1).ok_or("expected 'at' after 'tank_fill <fresh|salt>'")?;
            if !at_kw.eq_ignore_ascii_case("at") {
                return Err(format!("expected 'at' in 'tank_fill', got '{at_kw}'"));
            }
            let c = *rest.get(2).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(c)?;
            (ActionKind::TankFill { salinity, tx, ty }, 3, true)
        }
        "tank_drain" => {
            let at_kw = *rest.first().ok_or("expected 'at' after 'tank_drain'")?;
            if !at_kw.eq_ignore_ascii_case("at") {
                return Err(format!("expected 'at' in 'tank_drain', got '{at_kw}'"));
            }
            let c = *rest.get(1).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(c)?;
            (ActionKind::TankDrain { tx, ty }, 2, true)
        }
        "tank_height" => {
            let d_str = *rest.first().ok_or("missing height delta for 'tank_height'")?;
            let delta = d_str.parse::<i32>().map_err(|_| format!("invalid height delta '{d_str}'"))?;
            if delta == 0 {
                return Err("tank_height delta must be non-zero".to_string());
            }
            let at_kw = *rest.get(1).ok_or("expected 'at' after 'tank_height <delta>'")?;
            if !at_kw.eq_ignore_ascii_case("at") {
                return Err(format!("expected 'at' in 'tank_height', got '{at_kw}'"));
            }
            let c = *rest.get(2).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(c)?;
            (ActionKind::TankHeight { delta, tx, ty }, 3, true)
        }
        "tank_base" => {
            let d_str = *rest.first().ok_or("missing base delta for 'tank_base'")?;
            let delta = d_str.parse::<i32>().map_err(|_| format!("invalid base delta '{d_str}'"))?;
            if delta == 0 {
                return Err("tank_base delta must be non-zero".to_string());
            }
            let at_kw = *rest.get(1).ok_or("expected 'at' after 'tank_base <delta>'")?;
            if !at_kw.eq_ignore_ascii_case("at") {
                return Err(format!("expected 'at' in 'tank_base', got '{at_kw}'"));
            }
            let c = *rest.get(2).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(c)?;
            (ActionKind::TankBase { delta, tx, ty }, 3, true)
        }
        "tank_drag_height" => {
            let (selector, sel_consumed) = parse_entity_selector(rest)?;
            let d_str = *rest.get(sel_consumed).ok_or("missing height delta for 'tank_drag_height'")?;
            let delta = d_str.parse::<i32>().map_err(|_| format!("invalid height delta '{d_str}'"))?;
            if delta == 0 {
                return Err("tank_drag_height delta must be non-zero".to_string());
            }
            (ActionKind::TankDragHeight { selector, delta }, sel_consumed + 1, true)
        }
        "show_frequency" => {
            let freq_tok = *rest.first().ok_or("missing frequency ('never'/'infrequent'/'frequent'/'continuous') for 'show_frequency'")?;
            let frequency = match freq_tok.to_ascii_lowercase().as_str() {
                "never" => ShowFrequency::Never,
                "infrequent" => ShowFrequency::Infrequent,
                "frequent" => ShowFrequency::Frequent,
                "continuous" => ShowFrequency::Continuous,
                other => return Err(format!("invalid show frequency '{other}' (expected never/infrequent/frequent/continuous)")),
            };
            let at_kw = *rest.get(1).ok_or("expected 'at' after 'show_frequency <freq>'")?;
            if !at_kw.eq_ignore_ascii_case("at") {
                return Err(format!("expected 'at' in 'show_frequency', got '{at_kw}'"));
            }
            let c = *rest.get(2).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(c)?;
            (ActionKind::ShowFrequency { frequency, tx, ty }, 3, true)
        }
        "show_admission" => {
            let op_tok = *rest.first().ok_or("missing admission op ('inc', 'dec', or price) for 'show_admission'")?;
            let op = match op_tok.to_ascii_lowercase().as_str() {
                "inc" => ShowAdmissionOp::Inc,
                "dec" => ShowAdmissionOp::Dec,
                _ => {
                    let price = op_tok
                        .parse::<f32>()
                        .map_err(|_| format!("invalid show_admission value '{op_tok}' (expected inc/dec or float price)"))?;
                    if !price.is_finite() || price < 0.0 {
                        return Err(format!("show_admission price must be non-negative and finite, got '{op_tok}'"));
                    }
                    ShowAdmissionOp::Set(price)
                }
            };
            let species = (*rest.get(1).ok_or("missing species name for 'show_admission'")?).to_string();
            let at_kw = *rest.get(2).ok_or("expected 'at' after 'show_admission <op> <species>'")?;
            if !at_kw.eq_ignore_ascii_case("at") {
                return Err(format!("expected 'at' in 'show_admission', got '{at_kw}'"));
            }
            let c = *rest.get(3).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(c)?;
            (ActionKind::ShowAdmission { op, species, tx, ty }, 4, true)
        }
        "show_trick" => {
            let sub = *rest.first().ok_or("missing subcommand ('add'/'remove'/'up'/'down') for 'show_trick'")?;
            let idx_str = *rest.get(1).ok_or("missing trick index for 'show_trick'")?;
            let idx = idx_str
                .parse::<i32>()
                .map_err(|_| format!("invalid trick index '{idx_str}' (expected non-negative integer)"))?;
            if idx < 0 {
                return Err(format!("show_trick index must be non-negative, got {idx}"));
            }
            let op = match sub.to_ascii_lowercase().as_str() {
                "add" => ShowTrickOp::Add(idx),
                "remove" => ShowTrickOp::Remove(idx),
                "up" => ShowTrickOp::Up(idx),
                "down" => ShowTrickOp::Down(idx),
                other => return Err(format!("invalid show_trick subcommand '{other}' (expected add/remove/up/down)")),
            };
            let species = (*rest.get(2).ok_or("missing species name for 'show_trick'")?).to_string();
            let at_kw = *rest.get(3).ok_or("expected 'at' after 'show_trick <op> <index> <species>'")?;
            if !at_kw.eq_ignore_ascii_case("at") {
                return Err(format!("expected 'at' in 'show_trick', got '{at_kw}'"));
            }
            let c = *rest.get(4).ok_or("missing coordinates after 'at'")?;
            let (tx, ty) = parse_coords(c)?;
            (ActionKind::ShowTrick { op, species, tx, ty }, 5, true)
        }
        "admission" => {
            let op_tok = *rest.first().ok_or("missing admission op ('inc', 'dec', or price) for 'admission'")?;
            let op = match op_tok.to_ascii_lowercase().as_str() {
                "inc" => AdmissionOp::Inc,
                "dec" => AdmissionOp::Dec,
                _ => {
                    let price = op_tok
                        .parse::<f32>()
                        .map_err(|_| format!("invalid admission value '{op_tok}' (expected inc/dec or float price)"))?;
                    if !price.is_finite() || price < 0.0 {
                        return Err(format!("admission price must be non-negative and finite, got '{op_tok}'"));
                    }
                    AdmissionOp::Set(price)
                }
            };
            (ActionKind::Admission { op }, 1, true)
        }
        "marketing" => {
            let op_tok = *rest.first().ok_or("missing marketing op ('inc', 'dec', or level) for 'marketing'")?;
            let op = match op_tok.to_ascii_lowercase().as_str() {
                "inc" => MarketingOp::Inc,
                "dec" => MarketingOp::Dec,
                _ => {
                    let lvl = op_tok
                        .parse::<u32>()
                        .map_err(|_| format!("invalid marketing level '{op_tok}' (expected inc/dec or u32 level)"))?;
                    MarketingOp::Set(lvl)
                }
            };
            (ActionKind::Marketing { op }, 1, true)
        }
        "research_funding" => {
            let branch = (*rest.first().ok_or("missing branch name/index for 'research_funding'")?).to_string();
            let op_tok = *rest.get(1).ok_or("missing funding op ('inc' or 'dec') for 'research_funding'")?;
            let op = match op_tok.to_ascii_lowercase().as_str() {
                "inc" => FundingOp::Inc,
                "dec" => FundingOp::Dec,
                other => return Err(format!("invalid research_funding op '{other}' (expected inc/dec)")),
            };
            (ActionKind::ResearchFunding { branch, op }, 2, true)
        }
        "research_category" => {
            let branch = (*rest.first().ok_or("missing branch name/index for 'research_category'")?).to_string();
            let cat_tok = *rest.get(1).ok_or("missing category index or 'all' for 'research_category'")?;
            let category = if cat_tok.eq_ignore_ascii_case("all") {
                ResearchCategoryTarget::All
            } else {
                let idx = cat_tok
                    .parse::<usize>()
                    .map_err(|_| format!("invalid category index '{cat_tok}' (expected usize or 'all')"))?;
                ResearchCategoryTarget::Index(idx)
            };
            let state_tok = *rest.get(2).ok_or("missing state ('on' or 'off') for 'research_category'")?;
            let enabled = match state_tok.to_ascii_lowercase().as_str() {
                "on" => true,
                "off" => false,
                other => return Err(format!("invalid research_category state '{other}' (expected on/off)")),
            };
            (ActionKind::ResearchCategory { branch, category, enabled }, 3, true)
        }
        "rename" => {
            if rest.first().map(|s| s.eq_ignore_ascii_case("habitat")).unwrap_or(false) {
                let at_kw = *rest.get(1).ok_or("expected 'at' after 'rename habitat'")?;
                if !at_kw.eq_ignore_ascii_case("at") {
                    return Err(format!("expected 'at' in 'rename habitat', got '{at_kw}'"));
                }
                let c = *rest.get(2).ok_or("missing coordinates after 'at'")?;
                let (tx, ty) = parse_coords(c)?;
                let name = (*rest.get(3).ok_or("missing new name for 'rename habitat'")?).to_string();
                (ActionKind::Rename { target: RenameTarget::Habitat(tx, ty), name }, 4, true)
            } else {
                let (selector, sel_consumed) = parse_entity_selector(rest)?;
                let name = (*rest.get(sel_consumed).ok_or("missing new name for 'rename'")?).to_string();
                (ActionKind::Rename { target: RenameTarget::Entity(selector), name }, sel_consumed + 1, true)
            }
        }
        "upgrade" => {
            let (selector, sel_consumed) = parse_entity_selector(rest)?;
            let idx_str = *rest.get(sel_consumed).ok_or("missing upgrade index for 'upgrade'")?;
            let index = idx_str
                .parse::<u32>()
                .map_err(|_| format!("invalid upgrade index '{idx_str}' (expected u32)"))?;
            (ActionKind::Upgrade { selector, index }, sel_consumed + 1, true)
        }
        "undo" => (ActionKind::Undo, 0, true),
        "force_move" => {
            let (selector, consumed) = parse_entity_selector(rest)?;
            if rest.get(consumed) != Some(&"at") {
                return Err("expected 'at x,y' after the entity of 'force_move'".to_string());
            }
            let (tx, ty) = parse_coords(rest.get(consumed + 1).ok_or("missing coordinates for 'force_move'")?)?;
            (ActionKind::ForceMove { selector, tx, ty }, consumed + 2, true)
        }
        "force_fence" => {
            let type_spec = (*rest.first().ok_or("missing fence type for 'force_fence'")?).to_string();
            let coords = *rest.get(1).ok_or("missing coordinates for 'force_fence'")?;
            let (tx, ty) = parse_coords(coords)?;
            let edge = EdgeDir::parse(rest.get(2).ok_or("missing edge for 'force_fence'")?)?;
            (ActionKind::ForceFence { type_spec, tx, ty, edge }, 3, true)
        }
        "start_scenario" => {
            let path = (*rest.first().ok_or("missing scenario path for 'start_scenario'")?).to_string();
            let with_cash = rest.get(1).is_some_and(|token| token.eq_ignore_ascii_case("cash"));
            let cash = if with_cash {
                let token = *rest.get(2).ok_or("missing amount after 'cash'")?;
                token.parse::<i32>().map_err(|_| format!("invalid cash '{token}' (expected i32)"))?
            } else {
                -1
            };
            (ActionKind::StartScenario { path, cash }, if with_cash { 3 } else { 1 }, true)
        }
        "force_research" => (ActionKind::ForceResearch, 0, true),
        "add_resource" => {
            let resource = (*rest.first().ok_or("missing resource path for 'add_resource'")?).to_string();
            let file = (*rest.get(1).ok_or("missing file for 'add_resource'")?).into();
            (ActionKind::AddResource { resource, file }, 2, true)
        }
        "init_cheats" => (ActionKind::InitCheats, 0, true),
        "load_resource_zoo" => {
            let resource = (*rest.first().ok_or("missing resource path for 'load_resource_zoo'")?).to_string();
            let rename = rest.get(1).and_then(|token| token.split_once('=')).map(|(old, new)| (old.to_string(), new.to_string()));
            let consumed = 1 + usize::from(rename.is_some());
            (ActionKind::LoadResourceZoo { resource, rename }, consumed, true)
        }
        "attraction_attractiveness" => {
            let on = match *rest.first().ok_or("missing 'on' or 'off' for 'attraction_attractiveness'")? {
                "on" => true,
                "off" => false,
                other => return Err(format!("invalid attraction_attractiveness state '{other}' (expected on/off)")),
            };
            (ActionKind::AttractionAttractiveness { on }, 1, true)
        }
        "terraform_mode" => {
            let on = match *rest.first().ok_or("missing 'on' or 'off' for 'terraform_mode'")? {
                "on" => true,
                "off" => false,
                other => return Err(format!("invalid terraform_mode state '{other}' (expected on/off)")),
            };
            (ActionKind::TerraformMode { on }, 1, true)
        }
        "tolerance" => {
            let command = rest.first().ok_or("missing command for 'tolerance'")?.to_ascii_lowercase();
            let argument = rest.get(1).filter(|token| !token.eq_ignore_ascii_case("expect")).map(|token| token.to_string()).unwrap_or_default();
            let consumed = 1 + usize::from(!argument.is_empty());
            (ActionKind::Tolerance { command, argument }, consumed, false)
        }
        "reload" => match rest.first().map(|s| s.to_ascii_lowercase()).as_deref() {
            Some("bad_header") => (ActionKind::Reload { mode: ReloadMode::BadHeader }, 1, true),
            Some("bad_version") => (ActionKind::Reload { mode: ReloadMode::BadVersion }, 1, true),
            _ => (ActionKind::Reload { mode: ReloadMode::Normal }, 0, true),
        },
        other => return Err(format!("unknown action '{other}'")),
    };

    let (expect, dialogs) = parse_options(&rest[opt_start..], require_expect)?;
    Ok(ParsedLine::Action(ScriptAction { line_no, tick, raw: line.to_string(), kind, expect, dialogs }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_header_and_stage2_script_lines() {
        let text = "\
            # header\n\
            zoo Saved Games/reimplementation-test-zoo.zoo\n\
            ticks 1030\n\
            dt 55\n\
            save_every 10\n\
            # setup\n\
            0 cash 50000\n\
            5 place bench near entrance radius 12 expect ok\n\
            10 place polarbr near entity polarbr 0 radius 6 expect ok\n\
            12 place polarbr at 0,0 expect refused\n\
            15 remove entity bench -1 expect ok\n\
            18 remove entity polarbr -1 dialog no expect refused\n\
            20 remove entity polarbr -1 dialog yes expect ok\n\
            25 remove at 10,20 type bench expect any\n\
            30 dialog ok,yes\n\
        ";
        let script = Script::parse(text).expect("valid script");
        assert_eq!(script.header.zoo.as_deref(), Some("Saved Games/reimplementation-test-zoo.zoo"));
        assert_eq!(script.header.ticks, Some(1030));
        assert_eq!(script.header.dt, Some(55));
        assert_eq!(script.header.save_every, Some(10));
        assert_eq!(script.actions.len(), 8);
        assert_eq!(script.tick_dialogs.len(), 1);
        assert_eq!(script.actions[0].tick, 0);
        assert_eq!(script.actions[0].kind, ActionKind::Cash(50000.0));
        assert_eq!(script.actions[0].expect, Expect::Ok);
        assert_eq!(
            script.actions[1].kind,
            ActionKind::Place {
                type_spec: "bench".to_string(),
                rotation: None,
                target: PlaceTarget::Near { anchor: SearchAnchor::Entrance, radius: 12 },
            }
        );
        assert_eq!(
            script.actions[2].kind,
            ActionKind::Place {
                type_spec: "polarbr".to_string(),
                rotation: None,
                target: PlaceTarget::Near {
                    anchor: SearchAnchor::Entity(EntitySelector::NthOfType { type_spec: "polarbr".to_string(), index: 0 }),
                    radius: 6,
                },
            }
        );
        assert_eq!(script.actions[5].dialogs, vec![DialogAnswer::No]);
        assert_eq!(script.actions[5].expect, Expect::Refused);
        assert_eq!(script.actions[6].dialogs, vec![DialogAnswer::Yes]);
        assert_eq!(script.actions[7].expect, Expect::Any);
        assert_eq!(script.tick_dialogs[0].tick, 30);
        assert_eq!(script.tick_dialogs[0].answers, vec![DialogAnswer::Ok, DialogAnswer::Yes]);
        assert_eq!(script.max_tick(), Some(30));
    }

    #[test]
    fn parses_resource_and_setting_actions() {
        let script = Script::parse(
            "3 add_resource skeepr_test.cfg names.cfg expect ok
4 init_cheats expect ok
5 attraction_attractiveness on expect ok",
        )
        .unwrap();
        assert_eq!(script.actions[0].kind, ActionKind::AddResource { resource: "skeepr_test.cfg".to_string(), file: "names.cfg".into() });
        assert_eq!(script.actions[1].kind, ActionKind::InitCheats);
        assert_eq!(script.actions[2].kind, ActionKind::AttractionAttractiveness { on: true });
        assert!(Script::parse("3 add_resource only_one expect ok").is_err());
    }

    #[test]
    fn parses_force_move() {
        let script = Script::parse("3 force_move entity man 0 at 1,2 expect ok").unwrap();
        let selector = EntitySelector::NthOfType { type_spec: "man".to_string(), index: 0 };
        assert_eq!(script.actions[0].kind, ActionKind::ForceMove { selector, tx: 1, ty: 2 });
        assert!(Script::parse("3 force_move entity man 0 expect ok").is_err());
    }

    #[test]
    fn parses_load_resource_zoo() {
        let script = Script::parse(
            "3 load_resource_zoo scenario/scn15/scn15.zoo expect ok
4 load_resource_zoo scenario/scn15/scn15.zoo orchid=acacia expect ok",
        )
        .unwrap();
        let resource = "scenario/scn15/scn15.zoo".to_string();
        assert_eq!(script.actions[0].kind, ActionKind::LoadResourceZoo { resource: resource.clone(), rename: None });
        let rename = Some(("orchid".to_string(), "acacia".to_string()));
        assert_eq!(script.actions[1].kind, ActionKind::LoadResourceZoo { resource, rename });
        assert!(Script::parse("3 load_resource_zoo expect ok").is_err());
    }

    #[test]
    fn parses_start_scenario_and_force_research() {
        let script = Script::parse(
            "3 start_scenario scenario/scn03/scn03.scn expect ok
4 start_scenario a.scn cash 500 expect ok
5 force_research expect ok
",
        )
        .expect("valid script");
        assert_eq!(script.actions[0].kind, ActionKind::StartScenario { path: "scenario/scn03/scn03.scn".to_string(), cash: -1 });
        assert_eq!(script.actions[1].kind, ActionKind::StartScenario { path: "a.scn".to_string(), cash: 500 });
        assert_eq!(script.actions[2].kind, ActionKind::ForceResearch);
    }

    #[test]
    fn parses_terraform_mode() {
        let script = Script::parse("1 terraform_mode on expect ok
2 terraform_mode off expect ok
").expect("valid script");
        assert_eq!(script.actions[0].kind, ActionKind::TerraformMode { on: true });
        assert_eq!(script.actions[1].kind, ActionKind::TerraformMode { on: false });
        assert!(Script::parse("1 terraform_mode maybe expect ok
").is_err());
    }

    #[test]
    fn rejects_missing_expect_on_player_actions() {
        assert!(Script::parse("5 place bench at 10,10").is_err());
        assert!(Script::parse("5 remove entity bench 0").is_err());
        assert!(Script::parse("0 cash 1000").is_ok());
    }

    #[test]
    fn validates_headers_and_tick_dialogs() {
        assert!(Script::parse("dt 0\n").is_err());
        assert!(Script::parse("save_every 0\n").is_err());
        assert!(Script::parse("ticks 10\nticks 20\n").is_err());
        assert!(Script::parse("0 cash 100\nticks 20\n").is_err());
        assert!(Script::parse("0 dialog ok\n").is_err());
        assert!(Script::parse("5 dialog\n").is_err());
        assert!(Script::parse("5 dialog ok extra\n").is_err());
        assert!(Script::parse("save-every 5\n5 dialog ok\n").is_ok());
    }

    #[test]
    fn expect_matches_unresolved_only_for_any() {
        assert!(Expect::Ok.matches("ok"));
        assert!(!Expect::Ok.matches("refused"));
        assert!(!Expect::Ok.matches("unresolved"));
        assert!(!Expect::Ok.matches("error"));

        assert!(!Expect::Refused.matches("ok"));
        assert!(Expect::Refused.matches("refused"));
        assert!(!Expect::Refused.matches("unresolved"));
        assert!(!Expect::Refused.matches("error"));

        assert!(Expect::Any.matches("ok"));
        assert!(Expect::Any.matches("refused"));
        assert!(Expect::Any.matches("unresolved"));
        assert!(!Expect::Any.matches("error"));
    }

    #[test]
    fn rejects_actions_and_dialogs_past_max_tick() {
        let script = Script::parse("10 cash 5000\n25 dialog ok\n").expect("valid script");
        assert!(script.validate_max_tick(25).is_ok());
        assert!(script.validate_max_tick(24).is_err());
        let action_script = Script::parse("10 place bench at 5,5 expect ok\n").expect("valid script");
        assert!(action_script.validate_max_tick(10).is_ok());
        assert!(action_script.validate_max_tick(9).is_err());
    }

    #[test]
    fn parses_move_and_cancel_move_actions() {
        let text = "\
            10 move entity polarbr -1 near entity lion 0 radius 8 expect ok\n\
            12 move entity polarbr -1 to 0,0 expect refused\n\
            14 cancel_move entity polarbr -1 expect ok\n\
            16 cancel_move entity polarbr -1 to 10,10 expect ok\n\
        ";
        let script = Script::parse(text).expect("valid move/cancel_move script");
        assert_eq!(script.actions.len(), 4);
        assert_eq!(
            script.actions[0].kind,
            ActionKind::Move {
                selector: EntitySelector::NthOfType { type_spec: "polarbr".to_string(), index: -1 },
                target: PlaceTarget::Near {
                    anchor: SearchAnchor::Entity(EntitySelector::NthOfType { type_spec: "lion".to_string(), index: 0 }),
                    radius: 8,
                },
            }
        );
        assert_eq!(
            script.actions[1].kind,
            ActionKind::Move {
                selector: EntitySelector::NthOfType { type_spec: "polarbr".to_string(), index: -1 },
                target: PlaceTarget::At(0, 0),
            }
        );
        assert_eq!(
            script.actions[2].kind,
            ActionKind::CancelMove {
                selector: EntitySelector::NthOfType { type_spec: "polarbr".to_string(), index: -1 },
                preview_tile: None,
            }
        );
        assert_eq!(
            script.actions[3].kind,
            ActionKind::CancelMove {
                selector: EntitySelector::NthOfType { type_spec: "polarbr".to_string(), index: -1 },
                preview_tile: Some((10, 10)),
            }
        );
        assert!(Script::parse("10 move entity polarbr 0 to 5,5").is_err());
        assert!(Script::parse("10 cancel_move entity polarbr 0").is_err());
    }

    #[test]
    fn parses_assign_and_unassign_habitat_actions() {
        let text = "\
            10 assign_habitat entity keeper -1 near entity lion 0 radius 4 expect ok\n\
            12 assign_habitat entity keeper -1 at 0,0 expect refused\n\
            14 unassign_habitat entity keeper -1 near entity lion 0 expect ok\n\
            16 unassign_habitat entity keeper -1 all expect ok\n\
        ";
        let script = Script::parse(text).expect("valid staff habitat script");
        assert_eq!(script.actions.len(), 4);
        assert_eq!(
            script.actions[0].kind,
            ActionKind::AssignHabitat {
                selector: EntitySelector::NthOfType { type_spec: "keeper".to_string(), index: -1 },
                target: PlaceTarget::Near {
                    anchor: SearchAnchor::Entity(EntitySelector::NthOfType { type_spec: "lion".to_string(), index: 0 }),
                    radius: 4,
                },
            }
        );
        assert_eq!(
            script.actions[1].kind,
            ActionKind::AssignHabitat {
                selector: EntitySelector::NthOfType { type_spec: "keeper".to_string(), index: -1 },
                target: PlaceTarget::At(0, 0),
            }
        );
        assert_eq!(
            script.actions[2].kind,
            ActionKind::UnassignHabitat {
                selector: EntitySelector::NthOfType { type_spec: "keeper".to_string(), index: -1 },
                target: UnassignTarget::Habitat(PlaceTarget::Near {
                    anchor: SearchAnchor::Entity(EntitySelector::NthOfType { type_spec: "lion".to_string(), index: 0 }),
                    radius: 12,
                }),
            }
        );
        assert_eq!(
            script.actions[3].kind,
            ActionKind::UnassignHabitat {
                selector: EntitySelector::NthOfType { type_spec: "keeper".to_string(), index: -1 },
                target: UnassignTarget::All,
            }
        );
        assert!(Script::parse("10 assign_habitat entity keeper 0 at 5,5").is_err());
        assert!(Script::parse("10 unassign_habitat entity keeper 0 all").is_err());
    }

    #[test]
    fn parses_stage4_bulldoze_drag_and_move_gate_actions() {
        let text = "\
            5 bulldoze entity foliage 0 expect ok\n\
            6 bulldoze fence 10,12 n dialog yes expect ok\n\
            7 bulldoze rect 10,10 to 14,14 expect ok\n\
            8 drag chnlink from 20,20 edge n to 25,20 edge n expect ok\n\
            9 drag asphalt from 15,15 to 20,15 expect ok\n\
            10 move_gate fence 20,20 n expect ok\n\
        ";
        let script = Script::parse(text).expect("valid stage 4 script");
        assert_eq!(script.actions.len(), 6);
        assert_eq!(
            script.actions[0].kind,
            ActionKind::Bulldoze {
                target: BulldozeTarget::Entity(EntitySelector::NthOfType {
                    type_spec: "foliage".to_string(),
                    index: 0,
                }),
            }
        );
        assert_eq!(
            script.actions[1].kind,
            ActionKind::Bulldoze {
                target: BulldozeTarget::Entity(EntitySelector::FenceAt {
                    tx: 10,
                    ty: 12,
                    edge: EdgeDir::North,
                }),
            }
        );
        assert_eq!(script.actions[1].dialogs, vec![DialogAnswer::Yes]);
        assert_eq!(
            script.actions[2].kind,
            ActionKind::Bulldoze {
                target: BulldozeTarget::Rect { x1: 10, y1: 10, x2: 14, y2: 14 },
            }
        );
        assert_eq!(
            script.actions[3].kind,
            ActionKind::Drag {
                type_spec: "chnlink".to_string(),
                from: (20, 20),
                from_edge: Some(EdgeDir::North),
                to: (25, 20),
                to_edge: Some(EdgeDir::North),
            }
        );
        assert_eq!(
            script.actions[4].kind,
            ActionKind::Drag {
                type_spec: "asphalt".to_string(),
                from: (15, 15),
                from_edge: None,
                to: (20, 15),
                to_edge: None,
            }
        );
        assert_eq!(
            script.actions[5].kind,
            ActionKind::MoveGate {
                selector: EntitySelector::FenceAt { tx: 20, ty: 20, edge: EdgeDir::North },
            }
        );
        assert!(Script::parse("5 bulldoze fence 10,12 x expect ok").is_err());
        assert!(Script::parse("5 drag chnlink from 10,10 to 15,10").is_err());
        assert!(Script::parse("5 move_gate fence 10,10 n").is_err());
    }

    #[test]
    fn parses_rotation_and_set_price_actions() {
        let text = "\
            5 place burger rot 2 near entrance radius 12 expect ok\n\
            6 place bench rot 3 at 10,12 expect ok\n\
            8 set_price entity burger -1 4.50 expect ok\n\
            9 set_price at 10,12 type bench 2.00 expect refused\n\
        ";
        let script = Script::parse(text).expect("valid rotation/set_price script");
        assert_eq!(script.actions.len(), 4);
        assert_eq!(
            script.actions[0].kind,
            ActionKind::Place {
                type_spec: "burger".to_string(),
                rotation: Some(2),
                target: PlaceTarget::Near { anchor: SearchAnchor::Entrance, radius: 12 },
            }
        );
        assert_eq!(
            script.actions[1].kind,
            ActionKind::Place {
                type_spec: "bench".to_string(),
                rotation: Some(3),
                target: PlaceTarget::At(10, 12),
            }
        );
        assert_eq!(
            script.actions[2].kind,
            ActionKind::SetPrice {
                selector: EntitySelector::NthOfType { type_spec: "burger".to_string(), index: -1 },
                price: 4.5,
            }
        );
        assert_eq!(
            script.actions[3].kind,
            ActionKind::SetPrice {
                selector: EntitySelector::AtTile { tx: 10, ty: 12, type_spec: Some("bench".to_string()) },
                price: 2.0,
            }
        );
        assert!(Script::parse("5 place burger rot 4 at 10,10 expect ok").is_err());
        assert!(Script::parse("5 place burger rot -1 at 10,10 expect ok").is_err());
        assert!(Script::parse("8 set_price entity burger 0 4.50").is_err());
        assert!(Script::parse("8 set_price entity burger 0 expect ok").is_err());
    }

    #[test]
    fn parses_stage6_paint_and_terraform_actions() {
        let text = "\
            5 paint sand brush 3 at 10,12 expect ok\n\
            6 paint water brush 2 from 15,15 to 18,15 expect ok\n\
            7 paint fwater at entity lion 0 expect refused\n\
            8 paint snow brush 5 at 20,20 cancel expect ok\n\
            10 terraform raise smooth brush 2 steps 3 at 10,12 expect ok\n\
            12 terraform lower cliff brush 1 steps 2 at entity asphpath 0 expect ok\n\
            14 terraform flatten smooth brush 3 from 10,10 to 14,14 expect ok\n\
            16 terraform flatten cliff brush 2 at 12,12 cancel expect ok\n\
        ";
        let script = Script::parse(text).expect("valid stage 6 script");
        assert_eq!(script.actions.len(), 8);
        assert_eq!(
            script.actions[0].kind,
            ActionKind::Paint {
                terrain: "sand".to_string(),
                brush: 3,
                target: TerrainTarget::At(10, 12),
                cancel: false,
            }
        );
        assert_eq!(
            script.actions[1].kind,
            ActionKind::Paint {
                terrain: "water".to_string(),
                brush: 2,
                target: TerrainTarget::Stroke { from: (15, 15), to: (18, 15) },
                cancel: false,
            }
        );
        assert_eq!(
            script.actions[2].kind,
            ActionKind::Paint {
                terrain: "fwater".to_string(),
                brush: 1,
                target: TerrainTarget::AtEntity(EntitySelector::NthOfType {
                    type_spec: "lion".to_string(),
                    index: 0,
                }),
                cancel: false,
            }
        );
        assert_eq!(
            script.actions[3].kind,
            ActionKind::Paint {
                terrain: "snow".to_string(),
                brush: 5,
                target: TerrainTarget::At(20, 20),
                cancel: true,
            }
        );
        assert_eq!(
            script.actions[4].kind,
            ActionKind::Terraform {
                op: TerraformOp::Raise,
                style: TerraformStyle::Smooth,
                brush: 2,
                steps: 3,
                target: TerrainTarget::At(10, 12),
                cancel: false,
            }
        );
        assert_eq!(
            script.actions[5].kind,
            ActionKind::Terraform {
                op: TerraformOp::Lower,
                style: TerraformStyle::Cliff,
                brush: 1,
                steps: 2,
                target: TerrainTarget::AtEntity(EntitySelector::NthOfType {
                    type_spec: "asphpath".to_string(),
                    index: 0,
                }),
                cancel: false,
            }
        );
        assert_eq!(
            script.actions[6].kind,
            ActionKind::Terraform {
                op: TerraformOp::Flatten,
                style: TerraformStyle::Smooth,
                brush: 3,
                steps: 1,
                target: TerrainTarget::Stroke { from: (10, 10), to: (14, 14) },
                cancel: false,
            }
        );
        assert_eq!(
            script.actions[7].kind,
            ActionKind::Terraform {
                op: TerraformOp::Flatten,
                style: TerraformStyle::Cliff,
                brush: 2,
                steps: 1,
                target: TerrainTarget::At(12, 12),
                cancel: true,
            }
        );
        assert!(Script::parse("5 paint sand brush 0 at 10,10 expect ok").is_err());
        assert!(Script::parse("5 paint sand brush 6 at 10,10 expect ok").is_err());
        assert!(Script::parse("5 terraform raise steps 13 at 10,10 expect ok").is_err());
        assert!(Script::parse("5 terraform flatten steps 2 at 10,10 expect ok").is_err());
        assert!(Script::parse("5 terraform raise from 10,10 to 12,12 expect ok").is_err());
        assert!(Script::parse("5 paint sand at 10,10").is_err());
    }

    #[test]
    fn parses_stage7_tank_actions() {
        let text = "\
            5 tank_fill salt at 20,25 expect ok\n\
            6 tank_fill fresh at 20,25 expect refused\n\
            8 tank_drain at 20,25 expect ok\n\
            10 tank_height 2 at 20,25 expect ok\n\
            12 tank_height -1 at 20,25 expect ok\n\
            14 tank_base -1 at 20,25 expect ok\n\
            16 tank_drag_height fence 20,25 n 2 expect ok\n\
        ";
        let script = Script::parse(text).expect("valid stage 7 script");
        assert_eq!(script.actions.len(), 7);
        assert_eq!(script.actions[0].kind, ActionKind::TankFill { salinity: TankSalinity::Salt, tx: 20, ty: 25 });
        assert_eq!(script.actions[1].kind, ActionKind::TankFill { salinity: TankSalinity::Fresh, tx: 20, ty: 25 });
        assert_eq!(script.actions[2].kind, ActionKind::TankDrain { tx: 20, ty: 25 });
        assert_eq!(script.actions[3].kind, ActionKind::TankHeight { delta: 2, tx: 20, ty: 25 });
        assert_eq!(script.actions[4].kind, ActionKind::TankHeight { delta: -1, tx: 20, ty: 25 });
        assert_eq!(script.actions[5].kind, ActionKind::TankBase { delta: -1, tx: 20, ty: 25 });
        assert_eq!(
            script.actions[6].kind,
            ActionKind::TankDragHeight {
                selector: EntitySelector::FenceAt { tx: 20, ty: 25, edge: EdgeDir::North },
                delta: 2,
            }
        );
        assert!(Script::parse("5 tank_fill brackish at 20,25 expect ok").is_err());
        assert!(Script::parse("5 tank_height 0 at 20,25 expect ok").is_err());
        assert!(Script::parse("5 tank_base 0 at 20,25 expect ok").is_err());
        assert!(Script::parse("5 tank_drag_height fence 20,25 n 0 expect ok").is_err());
        assert!(Script::parse("5 tank_drain at 20,25").is_err());
    }

    #[test]
    fn parses_stage7a_show_actions() {
        let text = "\
            5 show_frequency continuous at 30,20 expect ok\n\
            6 show_frequency never at 30,20 expect ok\n\
            8 show_admission inc dolphin at 30,20 expect ok\n\
            9 show_admission dec dolphin at 30,20 expect ok\n\
            10 show_admission 15.50 dolphin at 30,20 expect ok\n\
            12 show_trick add 0 dolphin at 30,20 expect ok\n\
            13 show_trick remove 1 dolphin at 30,20 expect ok\n\
            14 show_trick up 1 dolphin at 30,20 expect ok\n\
            15 show_trick down 0 dolphin at 30,20 expect ok\n\
        ";
        let script = Script::parse(text).expect("valid stage 7a script");
        assert_eq!(script.actions.len(), 9);
        assert_eq!(script.actions[0].kind, ActionKind::ShowFrequency { frequency: ShowFrequency::Continuous, tx: 30, ty: 20 });
        assert_eq!(script.actions[1].kind, ActionKind::ShowFrequency { frequency: ShowFrequency::Never, tx: 30, ty: 20 });
        assert_eq!(script.actions[2].kind, ActionKind::ShowAdmission { op: ShowAdmissionOp::Inc, species: "dolphin".to_string(), tx: 30, ty: 20 });
        assert_eq!(script.actions[3].kind, ActionKind::ShowAdmission { op: ShowAdmissionOp::Dec, species: "dolphin".to_string(), tx: 30, ty: 20 });
        assert_eq!(script.actions[4].kind, ActionKind::ShowAdmission { op: ShowAdmissionOp::Set(15.5), species: "dolphin".to_string(), tx: 30, ty: 20 });
        assert_eq!(script.actions[5].kind, ActionKind::ShowTrick { op: ShowTrickOp::Add(0), species: "dolphin".to_string(), tx: 30, ty: 20 });
        assert_eq!(script.actions[6].kind, ActionKind::ShowTrick { op: ShowTrickOp::Remove(1), species: "dolphin".to_string(), tx: 30, ty: 20 });
        assert_eq!(script.actions[7].kind, ActionKind::ShowTrick { op: ShowTrickOp::Up(1), species: "dolphin".to_string(), tx: 30, ty: 20 });
        assert_eq!(script.actions[8].kind, ActionKind::ShowTrick { op: ShowTrickOp::Down(0), species: "dolphin".to_string(), tx: 30, ty: 20 });
        assert!(Script::parse("5 show_frequency daily at 30,20 expect ok").is_err());
        assert!(Script::parse("5 show_admission -5 dolphin at 30,20 expect ok").is_err());
        assert!(Script::parse("5 show_trick add -1 dolphin at 30,20 expect ok").is_err());
        assert!(Script::parse("5 show_trick swap 0 dolphin at 30,20 expect ok").is_err());
        assert!(Script::parse("5 show_frequency continuous at 30,20").is_err());
    }

    #[test]
    fn parses_stage8_management_actions() {
        let text = "\
            5 admission inc expect ok\n\
            6 admission dec expect ok\n\
            7 admission 25.50 expect ok\n\
            8 marketing inc expect ok\n\
            9 marketing dec expect ok\n\
            10 marketing 3 expect ok\n\
            11 research_funding conservation inc expect ok\n\
            12 research_funding 1 dec expect refused\n\
            13 research_category research 0 off expect ok\n\
            14 research_category conservation all on expect ok\n\
            15 rename entity keeper 0 \"Alice Keeper\" expect ok\n\
            16 rename entity lion 0 \"   \" expect refused\n\
            17 rename habitat at 20,25 \"Polar Palace\" expect ok\n\
            18 upgrade entity restrant 0 1 expect ok\n\
        ";
        let script = Script::parse(text).expect("valid stage 8 script");
        assert_eq!(script.actions.len(), 14);
        assert_eq!(script.actions[0].kind, ActionKind::Admission { op: AdmissionOp::Inc });
        assert_eq!(script.actions[1].kind, ActionKind::Admission { op: AdmissionOp::Dec });
        assert_eq!(script.actions[2].kind, ActionKind::Admission { op: AdmissionOp::Set(25.5) });
        assert_eq!(script.actions[3].kind, ActionKind::Marketing { op: MarketingOp::Inc });
        assert_eq!(script.actions[4].kind, ActionKind::Marketing { op: MarketingOp::Dec });
        assert_eq!(script.actions[5].kind, ActionKind::Marketing { op: MarketingOp::Set(3) });
        assert_eq!(
            script.actions[6].kind,
            ActionKind::ResearchFunding { branch: "conservation".to_string(), op: FundingOp::Inc }
        );
        assert_eq!(
            script.actions[7].kind,
            ActionKind::ResearchFunding { branch: "1".to_string(), op: FundingOp::Dec }
        );
        assert_eq!(
            script.actions[8].kind,
            ActionKind::ResearchCategory {
                branch: "research".to_string(),
                category: ResearchCategoryTarget::Index(0),
                enabled: false,
            }
        );
        assert_eq!(
            script.actions[9].kind,
            ActionKind::ResearchCategory {
                branch: "conservation".to_string(),
                category: ResearchCategoryTarget::All,
                enabled: true,
            }
        );
        assert_eq!(
            script.actions[10].kind,
            ActionKind::Rename {
                target: RenameTarget::Entity(EntitySelector::NthOfType {
                    type_spec: "keeper".to_string(),
                    index: 0,
                }),
                name: "Alice Keeper".to_string(),
            }
        );
        assert_eq!(
            script.actions[11].kind,
            ActionKind::Rename {
                target: RenameTarget::Entity(EntitySelector::NthOfType {
                    type_spec: "lion".to_string(),
                    index: 0,
                }),
                name: "   ".to_string(),
            }
        );
        assert_eq!(
            script.actions[12].kind,
            ActionKind::Rename {
                target: RenameTarget::Habitat(20, 25),
                name: "Polar Palace".to_string(),
            }
        );
        assert_eq!(
            script.actions[13].kind,
            ActionKind::Upgrade {
                selector: EntitySelector::NthOfType {
                    type_spec: "restrant".to_string(),
                    index: 0,
                },
                index: 1,
            }
        );
        assert!(Script::parse("5 admission -1 expect ok").is_err());
        assert!(Script::parse("5 marketing -1 expect ok").is_err());
        assert!(Script::parse("5 research_funding research max expect ok").is_err());
        assert!(Script::parse("5 research_category research 0 maybe expect ok").is_err());
        assert!(Script::parse("5 rename entity keeper 0 \"unterminated expect ok").is_err());
        assert!(Script::parse("5 upgrade entity restrant 0 -1 expect ok").is_err());
        assert!(Script::parse("5 admission inc").is_err());
    }

    #[test]
    fn keeps_hash_inside_quotes() {
        let script = Script::parse("5 rename entity lion 0 \"A #1\" expect ok # \"trailing\"\n").expect("valid script");
        assert_eq!(
            script.actions[0].kind,
            ActionKind::Rename {
                target: RenameTarget::Entity(EntitySelector::NthOfType { type_spec: "lion".to_string(), index: 0 }),
                name: "A #1".to_string(),
            }
        );
        assert_eq!(script.actions[0].expect, Expect::Ok);
    }

    #[test]
    fn parses_stage9_undo_action() {
        let text = "\
            5 undo expect ok\n\
            6 undo expect refused\n\
            7 undo dialog ok expect refused\n\
            8 undo expect any\n\
        ";
        let script = Script::parse(text).expect("valid stage 9 script");
        assert_eq!(script.actions.len(), 4);
        assert_eq!(script.actions[0].kind, ActionKind::Undo);
        assert_eq!(script.actions[0].expect, Expect::Ok);
        assert_eq!(script.actions[1].expect, Expect::Refused);
        assert_eq!(script.actions[2].dialogs, vec![DialogAnswer::Ok]);
        assert_eq!(script.actions[2].expect, Expect::Refused);
        assert_eq!(script.actions[3].expect, Expect::Any);
        assert!(Script::parse("5 undo").is_err());
        assert!(Script::parse("5 undo extra expect ok").is_err());
    }

    #[test]
    fn parses_stage10_reload_action() {
        let text = "\
            40 reload expect ok\n\
            41 reload bad_header expect refused\n\
            42 reload bad_version expect refused\n\
            43 reload expect any\n\
        ";
        let script = Script::parse(text).expect("valid stage 10 script");
        assert_eq!(script.actions.len(), 4);
        assert_eq!(script.actions[0].kind, ActionKind::Reload { mode: ReloadMode::Normal });
        assert_eq!(script.actions[0].expect, Expect::Ok);
        assert_eq!(script.actions[1].kind, ActionKind::Reload { mode: ReloadMode::BadHeader });
        assert_eq!(script.actions[1].expect, Expect::Refused);
        assert_eq!(script.actions[2].kind, ActionKind::Reload { mode: ReloadMode::BadVersion });
        assert_eq!(script.actions[2].expect, Expect::Refused);
        assert_eq!(script.actions[3].kind, ActionKind::Reload { mode: ReloadMode::Normal });
        assert_eq!(script.actions[3].expect, Expect::Any);
        assert!(Script::parse("40 reload").is_err());
        assert!(Script::parse("40 reload bogus expect ok").is_err());
    }

    #[test]
    fn parses_force_fence() {
        let script = Script::parse("3 force_fence chainlnk 30,35 w expect ok
").expect("valid script");
        assert_eq!(script.actions[0].kind, ActionKind::ForceFence { type_spec: "chainlnk".to_string(), tx: 30, ty: 35, edge: EdgeDir::West });
    }

    #[test]
    fn parses_tolerance_actions() {
        let script = Script::parse("0 tolerance panels\n1 tolerance save Base.zoo\n2 tolerance inject all expect any\n").expect("valid script");
        let tolerance = |command: &str, argument: &str| ActionKind::Tolerance { command: command.to_string(), argument: argument.to_string() };
        assert_eq!(script.actions[0].kind, tolerance("panels", ""));
        assert_eq!(script.actions[0].expect, Expect::Ok);
        assert_eq!(script.actions[1].kind, tolerance("save", "Base.zoo"));
        assert_eq!(script.actions[2].kind, tolerance("inject", "all"));
        assert_eq!(script.actions[2].expect, Expect::Any);
        assert!(Script::parse("0 tolerance\n").is_err());
    }

    #[test]
    fn parses_stage11_auto_dialog_header() {
        let text = "\
            zoo Saved Games/two-empty-exhibits.zoo\n\
            auto_dialog accept\n\
            5 undo expect any\n\
        ";
        let script = Script::parse(text).expect("valid auto_dialog accept script");
        assert_eq!(script.header.auto_dialog, Some(AutoDialog::Accept));
        assert_eq!(AutoDialog::Accept.answer_for_style(4), DialogAnswer::Yes);
        assert_eq!(AutoDialog::Accept.answer_for_style(0), DialogAnswer::Ok);
        assert_eq!(AutoDialog::Decline.answer_for_style(4), DialogAnswer::No);
        assert_eq!(AutoDialog::Decline.answer_for_style(1), DialogAnswer::Cancel);
        assert_eq!(AutoDialog::Decline.answer_for_style(0), DialogAnswer::Ok);
        assert!(Script::parse("auto_dialog decline\n5 undo expect any\n").is_ok());
        assert!(Script::parse("auto_dialog maybe\n5 undo expect any\n").is_err());
        assert!(Script::parse("5 undo expect any\nauto_dialog accept\n").is_err());
    }
}
