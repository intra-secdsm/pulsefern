//! Controls for playing live: macros, an XY pad, a filter over everything and
//! beat repeat. The project stores their resting position; [`Live`] holds
//! what is being played on top of it until that is saved or reset.
use crate::*;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::BTreeMap;

pub const MACROS: usize = 8;
/// Destinations one macro can have.
pub const MAX_ROUTES: usize = 16;

/// A mixer channel, named so that reordering tracks does not matter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Place {
    Track(TrackId),
    Return(u8),
    Master,
}

/// One destination of a macro.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub place: Place,
    pub target: Target,
    /// Added to the knob's position at full macro travel; 1 is the knob's
    /// whole range.
    pub amount: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    pub routes: Vec<Route>,
}

/// What one direction of the XY pad moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    Macro(u8),
    Filter,
    Resonance,
}

impl Axis {
    pub fn all() -> impl Iterator<Item = Axis> {
        (0..MACROS as u8).map(Axis::Macro).chain([Axis::Filter, Axis::Resonance])
    }
}

/// Where the performance controls stand.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Position {
    pub macros: [f32; MACROS],
    /// Low-pass below zero, high-pass above, off in the middle.
    pub filter: f32,
    pub resonance: f32,
    /// Index into [`DIVISIONS`].
    pub division: u8,
    /// Share of each repeat that sounds.
    pub gate: f32,
    /// How much quieter every repeat gets.
    pub fade: f32,
}

impl Default for Position {
    fn default() -> Self {
        Self { macros: [0.0; MACROS], filter: 0.0, resonance: 0.2, division: 2, gate: 1.0, fade: 0.0 }
    }
}

impl Position {
    /// Value of an axis over its whole travel, 0 to 1.
    pub fn axis(&self, a: Axis) -> f32 {
        match a {
            Axis::Macro(i) => self.macros.get(i as usize).copied().unwrap_or(0.0),
            Axis::Filter => self.filter * 0.5 + 0.5,
            Axis::Resonance => self.resonance,
        }
    }
    pub fn set_axis(&mut self, a: Axis, v: f32) {
        let v = v.clamp(0.0, 1.0);
        match a {
            Axis::Macro(i) => {
                if let Some(m) = self.macros.get_mut(i as usize) {
                    *m = v;
                }
            }
            // A dead zone makes "off" easy to find by hand.
            Axis::Filter => self.filter = if (v - 0.5).abs() < 0.02 { 0.0 } else { v * 2.0 - 1.0 },
            Axis::Resonance => self.resonance = v,
        }
    }
    fn is_valid(&self) -> bool {
        let unit = |v: f32| (0.0..=1.0).contains(&v);
        self.macros.iter().all(|m| unit(*m))
            && (-1.0..=1.0).contains(&self.filter)
            && unit(self.resonance)
            && unit(self.gate)
            && unit(self.fade)
            && (self.division as usize) < DIVISIONS.len()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Performance {
    /// Always [`MACROS`] entries.
    pub macros: Vec<Macro>,
    pub x: Axis,
    pub y: Axis,
    pub position: Position,
    /// Whether beat repeat is held down. Never stored.
    #[serde(skip)]
    pub repeating: bool,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            macros: (1..=MACROS).map(|i| Macro { name: format!("Macro {i}"), routes: vec![] }).collect(),
            x: Axis::Filter,
            y: Axis::Resonance,
            position: Position::default(),
            repeating: false,
        }
    }
}

impl Performance {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
    /// Whether any macro currently moves something.
    fn moves(&self) -> bool {
        self.macros.iter().zip(&self.position.macros).any(|(m, v)| *v != 0.0 && !m.routes.is_empty())
    }
    pub(crate) fn drop_track(&mut self, id: TrackId) {
        self.macros.iter_mut().for_each(|m| m.routes.retain(|r| r.place != Place::Track(id)));
    }
    /// Give one macro a destination, or change the amount of the one it has.
    /// Returns false when the macro is full.
    pub fn set_route(&mut self, i: usize, route: Route) -> bool {
        let Some(m) = self.macros.get_mut(i) else { return false };
        match m.routes.iter().position(|r| r.place == route.place && r.target == route.target) {
            Some(k) => m.routes[k].amount = route.amount,
            None if m.routes.len() < MAX_ROUTES => m.routes.push(route),
            None => return false,
        }
        true
    }
    /// How far the macros move a knob at `at`, or `None` if none reaches it.
    pub fn offset(&self, at: &Position, place: Place, target: Target) -> Option<f32> {
        let of = |(m, v): (&Macro, &f32)| {
            m.routes.iter().find(|r| r.place == place && r.target == target).map(|r| r.amount * v)
        };
        let mut found = self.macros.iter().zip(&at.macros).filter_map(of).peekable();
        found.peek().is_some().then(|| found.sum())
    }
    pub(crate) fn check(&self, p: &Project) -> Result<(), String> {
        if self.macros.len() != MACROS || !self.position.is_valid() {
            return Err("invalid performance controls".into());
        }
        if [self.x, self.y].iter().any(|a| matches!(a, Axis::Macro(i) if *i as usize >= MACROS)) {
            return Err("the XY pad refers to a missing macro".into());
        }
        for m in &self.macros {
            if m.routes.len() > MAX_ROUTES
                || m.routes.iter().any(|r| !(-1.0..=1.0).contains(&r.amount) || !p.has_place(r.place))
            {
                return Err(format!("macro \"{}\" has invalid destinations", m.name));
            }
        }
        Ok(())
    }
}

impl Project {
    pub fn has_place(&self, c: Place) -> bool {
        match c {
            Place::Track(t) => self.track(t).is_some(),
            Place::Return(i) => (i as usize) < self.returns.len(),
            Place::Master => true,
        }
    }
    pub fn place_name(&self, c: Place) -> &str {
        match c {
            Place::Track(t) => self.track(t).map_or("Missing track", |t| &t.name),
            Place::Return(i) => self.returns.get(i as usize).map_or("Missing return", |b| &b.name),
            Place::Master => &self.master.name,
        }
    }
    fn bus(&self, c: Place) -> Option<&Bus> {
        match c {
            Place::Track(_) => None,
            Place::Return(i) => self.returns.get(i as usize),
            Place::Master => Some(&self.master),
        }
    }
    pub fn spec_at(&self, c: Place, t: Target) -> Option<&'static ParamSpec> {
        match (c, t) {
            (Place::Track(id), _) => self.track(id)?.spec(t),
            (_, Target::Inst(_)) => None,
            (_, Target::Strip(i)) => STRIP.get(i as usize),
            (_, Target::Fx { slot, param }) => {
                self.bus(c)?.effects.get(slot as usize)?.kind.specs().get(param as usize)
            }
        }
    }
    pub fn value_at(&self, c: Place, t: Target) -> Option<f32> {
        match (c, t) {
            (Place::Track(id), _) => self.track(id)?.base_value(t),
            (_, Target::Inst(_)) => None,
            (_, Target::Strip(i)) => self.bus(c)?.strip.get(i as usize).copied(),
            (_, Target::Fx { slot, param }) => {
                self.bus(c)?.effects.get(slot as usize)?.params.get(param as usize).copied()
            }
        }
    }
    pub fn set_at(&mut self, c: Place, t: Target, v: f32) {
        let Some(v) = self.spec_at(c, t).map(|s| s.sanitize(v)) else { return };
        let bus = match c {
            Place::Track(id) => {
                if let Some(x) = self.track_mut(id) {
                    x.set_base(t, v);
                }
                return;
            }
            Place::Return(i) => self.returns.get_mut(i as usize),
            Place::Master => Some(&mut self.master),
        };
        let slot = bus.and_then(|b| match t {
            Target::Inst(_) => None,
            Target::Strip(i) => b.strip.get_mut(i as usize),
            Target::Fx { slot, param } => b.effects.get_mut(slot as usize)?.params.get_mut(param as usize),
        });
        if let Some(s) = slot {
            *s = v;
        }
    }
    /// Everything on a channel that a macro can move.
    pub fn targets_at(&self, c: Place) -> Vec<Target> {
        let mut v: Vec<Target> = vec![];
        let track = if let Place::Track(id) = c { self.track(id) } else { None };
        if let Some(t) = track {
            let i = &t.instrument;
            if i.is_drum() {
                let one = |l: usize| (0..drum::COUNT as u16).map(move |p| Target::Inst(l as u16 * DRUM_STRIDE + p));
                v.extend((0..i.lanes.len()).flat_map(one));
            } else {
                v.extend((0..i.params.len() as u16).map(Target::Inst));
            }
        }
        // Buses have the strip of a track without its sends.
        let sends = [strip::SEND_A, strip::SEND_B];
        v.extend((0..STRIP.len()).filter(|i| track.is_some() || !sends.contains(i)).map(|i| Target::Strip(i as u8)));
        let fx = track.map(|t| &t.effects).or(self.bus(c).map(|b| &b.effects));
        for (s, e) in fx.into_iter().flatten().enumerate() {
            v.extend((0..e.kind.specs().len() as u8).map(|param| Target::Fx { slot: s as u8, param }));
        }
        v
    }
    /// Name of a control on any channel.
    pub fn target_name_at(&self, c: Place, t: Target) -> String {
        match (c, t) {
            (Place::Track(id), _) => self.track(id).map_or("Missing parameter".into(), |x| x.target_name(t)),
            (_, Target::Fx { slot, .. }) => match (self.spec_at(c, t), self.bus(c)) {
                (Some(s), Some(b)) => format!("{}: {}", b.effects[slot as usize].kind.name(), s.name),
                _ => "Missing parameter".into(),
            },
            _ => self.spec_at(c, t).map_or("Missing parameter", |s| s.name).into(),
        }
    }

    /// Follow inserts that were moved or removed; see [`Track::remap_fx`].
    pub fn remap_effects(&mut self, c: Place, map: &[Option<u8>]) {
        if let Place::Track(id) = c
            && let Some(t) = self.track_mut(id)
        {
            t.remap_fx(map);
        }
        for m in &mut self.performance.macros {
            m.routes.retain_mut(|r| r.place != c || remap_target(&mut r.target, map));
        }
    }

    /// The project as it sounds: macros are added to the knobs they reach.
    /// Several macros on one knob add up, and the knob's range is the limit.
    pub fn performed(&self) -> Cow<'_, Project> {
        if !self.performance.moves() {
            return Cow::Borrowed(self);
        }
        let mut sum: Vec<(Place, Target, f32)> = vec![];
        for (m, v) in self.performance.macros.iter().zip(&self.performance.position.macros) {
            for r in &m.routes {
                match sum.iter_mut().find(|s| s.0 == r.place && s.1 == r.target) {
                    Some(s) => s.2 += r.amount * v,
                    None => sum.push((r.place, r.target, r.amount * v)),
                }
            }
        }
        let mut p = self.clone();
        for (c, t, d) in sum.into_iter().filter(|s| s.2 != 0.0) {
            if let (Some(s), Some(v)) = (self.spec_at(c, t), self.value_at(c, t)) {
                p.set_at(c, t, s.from_norm(s.to_norm(v) + d));
            }
        }
        Cow::Owned(p)
    }
}

/// Update one target after inserts moved. False when its effect is gone.
pub(crate) fn remap_target(t: &mut Target, map: &[Option<u8>]) -> bool {
    match t {
        Target::Fx { slot, .. } => match map.get(*slot as usize).copied().flatten() {
            Some(n) => {
                *slot = n;
                true
            }
            None => false,
        },
        _ => true,
    }
}

/// What is being played over the project and is not part of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Live {
    /// `None` while the controls rest where the project has them.
    position: Option<Position>,
    pub repeating: bool,
    /// Mute and solo of the tracks where they differ from the project.
    mutes: BTreeMap<TrackId, (bool, bool)>,
    /// Hear the project without any performance control.
    pub bypass: bool,
}

impl Live {
    pub fn position(&self, p: &Project) -> Position {
        self.position.unwrap_or(p.performance.position)
    }
    pub fn set_position(&mut self, p: &Project, v: Position) {
        self.position = (v != p.performance.position).then_some(v);
    }
    /// Mute and solo as performed.
    pub fn mute(&self, t: &Track) -> (bool, bool) {
        self.mutes.get(&t.id).copied().unwrap_or((t.mute, t.solo))
    }
    pub fn set_mute(&mut self, t: &Track, v: (bool, bool)) {
        if v == (t.mute, t.solo) {
            self.mutes.remove(&t.id);
        } else {
            self.mutes.insert(t.id, v);
        }
    }
    /// Give the track back to the project's own mute and solo.
    pub fn release(&mut self, t: TrackId) {
        self.mutes.remove(&t);
    }
    /// Forget what no longer differs from the project, or no longer exists.
    pub fn prune(&mut self, p: &Project) {
        self.mutes.retain(|id, v| p.track(*id).is_some_and(|t| *v != (t.mute, t.solo)));
        self.position.take_if(|v| *v == p.performance.position);
    }
    /// Whether an export would sound different from what is played now. Beat
    /// repeat does not count: it is never exported.
    pub fn audible(&self, p: &Project) -> bool {
        let sound = |x: &Position| (x.macros, x.filter, if x.filter == 0.0 { 0.0 } else { x.resonance });
        !self.mutes.is_empty() || sound(&self.position(p)) != sound(&p.performance.position)
    }
    /// Whether there is anything to save or reset.
    pub fn changed(&self) -> bool {
        self.position.is_some() || !self.mutes.is_empty()
    }
    /// Return to what the project has. Bypass stays as it is.
    pub fn reset(&mut self) {
        *self = Self { bypass: self.bypass, ..Self::default() };
    }
    /// Write the performed state into the project. Call [`Self::reset`] after.
    pub fn save(&self, p: &mut Project) {
        if let Some(v) = self.position {
            p.performance.position = v;
        }
        for t in &mut p.tracks {
            (t.mute, t.solo) = self.mute(t);
        }
    }
    /// The project as it should sound right now.
    pub fn apply<'a>(&self, p: &'a Project) -> Cow<'a, Project> {
        if self.bypass {
            if p.performance.position == Position::default() {
                return Cow::Borrowed(p);
            }
            let mut q = p.clone();
            q.performance.position = Position::default();
            return Cow::Owned(q);
        }
        if !self.changed() && !self.repeating {
            return Cow::Borrowed(p);
        }
        let mut q = p.clone();
        self.save(&mut q);
        q.performance.repeating = self.repeating;
        Cow::Owned(q)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> (Project, TrackId) {
        let mut p = Project::empty();
        let t = p.add_track("Lead", Instrument::new(InstrumentKind::Poly)).unwrap();
        let e = Effect::new(SlotId(p.fresh()), EffectKind::Filter);
        p.tracks[0].effects.push(e);
        (p, t)
    }
    const CUTOFF: Target = Target::Inst(synth::CUTOFF as u16);
    const FX: Target = Target::Fx { slot: 0, param: 1 };

    #[test]
    fn macros_add_to_knobs_within_their_range() {
        let (mut p, t) = project();
        let at = Place::Track(t);
        p.set_at(at, CUTOFF, 600.0);
        let spec = p.spec_at(at, CUTOFF).unwrap();
        for (i, amount) in [(0, 0.5), (1, -0.25)] {
            assert!(p.performance.set_route(i, Route { place: at, target: CUTOFF, amount }));
        }
        assert!(p.performance.set_route(0, Route { place: Place::Master, target: Target::Strip(0), amount: -1.0 }));
        p.validate().unwrap();
        assert!(matches!(p.performed(), Cow::Borrowed(_)), "macros at zero change nothing");
        let norm = |p: &Project| spec.to_norm(p.value_at(at, CUTOFF).unwrap());
        let rest = norm(&p);
        p.performance.position.macros[0] = 1.0;
        let up = p.performed().into_owned();
        assert!((norm(&up) - (rest + 0.5).min(1.0)).abs() < 1e-3);
        assert_eq!(up.master.strip[strip::VOLUME], -60.0);
        p.performance.position.macros[1] = 1.0;
        assert!((norm(&p.performed()) - (rest + 0.25)).abs() < 1e-3, "two macros add up");
        assert_eq!(p.value_at(at, CUTOFF), Some(600.0), "the knob itself stays put");
    }

    #[test]
    fn routes_follow_effects_and_leave_with_their_track() {
        let (mut p, t) = project();
        let at = Place::Track(t);
        p.performance.set_route(2, Route { place: at, target: FX, amount: 1.0 });
        p.performance.set_route(2, Route { place: Place::Master, target: FX, amount: 1.0 });
        p.remap_effects(at, &[Some(3)]);
        let slots = |p: &Project| p.performance.macros[2].routes.iter().map(|r| r.target).collect::<Vec<_>>();
        assert_eq!(slots(&p), [Target::Fx { slot: 3, param: 1 }, FX], "only the channel that changed");
        p.remap_effects(Place::Master, &[None]);
        assert_eq!(slots(&p).len(), 1);
        p.remove_track(t);
        assert!(slots(&p).is_empty());
        p.validate().unwrap();
    }

    #[test]
    fn every_offered_destination_can_be_moved() {
        let (mut p, _) = project();
        for k in InstrumentKind::ALL {
            p.add_track(k.name(), Instrument::new(k)).unwrap();
        }
        let places: Vec<Place> = p
            .tracks
            .iter()
            .map(|t| Place::Track(t.id))
            .chain([Place::Return(0), Place::Return(1), Place::Master])
            .collect();
        for c in places {
            let all = p.targets_at(c);
            assert!(all.len() >= 5);
            for t in all {
                assert!(p.spec_at(c, t).is_some() && p.value_at(c, t).is_some(), "{c:?} {t:?}");
                assert!(!p.target_name_at(c, t).contains("Missing"));
            }
        }
    }

    #[test]
    fn live_state_knows_what_would_be_lost() {
        let (mut p, t) = project();
        p.performance.set_route(0, Route { place: Place::Track(t), target: CUTOFF, amount: 0.5 });
        let mut live = Live::default();
        let mut at = live.position(&p);
        at.macros[0] = 0.5;
        assert_eq!(p.performance.offset(&at, Place::Track(t), CUTOFF), Some(0.25));
        assert_eq!(p.performance.offset(&at, Place::Track(t), FX), None);
        at.macros[0] = 0.0;
        at.division = 5;
        live.set_position(&p, at);
        assert!(live.changed() && !live.audible(&p), "a repeat length cannot be heard in an export");
        live.set_mute(&p.tracks[0], (true, false));
        assert!(live.audible(&p));
        p.tracks[0].mute = true;
        p.performance.position = at;
        live.prune(&p);
        assert!(!live.changed());
    }

    #[test]
    fn a_macro_holds_a_limited_number_of_routes() {
        let (mut p, _) = project();
        for i in 0..MAX_ROUTES as u16 {
            let r = Route { place: Place::Master, target: Target::Inst(i), amount: 0.1 };
            assert!(p.performance.set_route(0, r));
            assert!(p.performance.set_route(0, Route { amount: 0.2, ..r }), "the same one again");
        }
        let r = Route { place: Place::Master, target: Target::Strip(0), amount: 0.1 };
        assert!(!p.performance.set_route(0, r));
        assert_eq!(p.performance.macros[0].routes.len(), MAX_ROUTES);
        assert!(p.performance.macros[0].routes.iter().all(|r| r.amount == 0.2));
    }

    #[test]
    fn live_changes_are_saved_or_dropped_as_a_whole() {
        let (mut p, _) = project();
        let mut live = Live::default();
        assert!(matches!(live.apply(&p), Cow::Borrowed(_)));
        let mut v = live.position(&p);
        v.filter = -0.5;
        live.set_position(&p, v);
        live.set_mute(&p.tracks[0], (true, false));
        live.repeating = true;
        let q = live.apply(&p).into_owned();
        assert!(q.tracks[0].mute && q.performance.repeating && q.performance.position.filter == -0.5);
        live.bypass = true;
        assert!(!live.apply(&p).tracks[0].mute, "bypassed");
        live.bypass = false;

        let before = p.clone();
        live.save(&mut p);
        assert!(p.tracks[0].mute && p.performance.position.filter == -0.5 && !p.performance.repeating);
        live.reset();
        assert!(!live.changed());
        live.bypass = true;
        assert_eq!(live.apply(&p).performance.position, Position::default(), "bypass reaches the saved position too");
        live.bypass = false;
        assert!(matches!(live.apply(&before), Cow::Borrowed(_)));
        // Moving a control back to where it was leaves nothing to save.
        let mut v = live.position(&before);
        v.macros[3] = 0.7;
        live.set_position(&before, v);
        assert!(live.changed());
        live.set_position(&before, before.performance.position);
        assert!(!live.changed());
    }

    #[test]
    fn bad_performance_data_is_refused() {
        let bad: [fn(&mut Performance); 6] = [
            |p| p.macros.truncate(3),
            |p| p.position.filter = f32::NAN,
            |p| p.position.division = 99,
            |p| p.x = Axis::Macro(8),
            |p| p.macros[0].routes.push(Route { place: Place::Return(7), target: Target::Strip(0), amount: 0.0 }),
            |p| p.macros[0].routes.push(Route { place: Place::Master, target: Target::Strip(0), amount: 3.0 }),
        ];
        for f in bad {
            let (mut p, _) = project();
            f(&mut p.performance);
            assert!(p.validate().is_err());
        }
    }
}
