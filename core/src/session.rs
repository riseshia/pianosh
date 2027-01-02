//! An arrangement being made easier, by eye and ear, one choice at a time.

const TICKS: i32 = crate::note::TICKS;
const STAGES: usize = crate::restyle::STAGES.len();

/// A song as it was found in a recording.
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Song {
    pub name: String,
    pub notes: Vec<crate::note::Note>,
    /// The same with less for the left hand, for "A little easier" and "Easy", if `compose` makes them. Songs that
    /// an earlier version made do not have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easier: Option<[Vec<crate::note::Note>; 2]>,
    /// What the band played, arranged as closely as possible, if `notes` are composed anew. The easier versions are
    /// made of this.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heard: Option<Vec<crate::note::Note>>,
    /// Which of the `notes` the left hand plays, if that is known. Otherwise it has to be guessed from what is in reach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<crate::note::Places>,
    /// The same for the notes of **Easy**. The tune is all that its right hand plays then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easy_left: Option<crate::note::Places>,
    pub bars: Vec<crate::note::Bar>,
    pub seconds_per_beat: f64,
    /// Seconds from the first beat to the last.
    pub duration: f64,
    /// What is sung, when that is known.
    pub tune: Option<crate::arrange::Tune>,
    pub sections: Vec<crate::phrases::Section>,
    /// Positions from which the ending slows down, with the share of the normal tempo.
    pub slowing: Vec<(i32, f64)>,
    /// Positions from which the song goes on at another tempo, with its share of the normal one.
    #[serde(default)]
    pub paces: Vec<(i32, f64)>,
    /// Where the whole band is silent for a moment, from one position to another, and after its end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<(i32, i32)>,
    /// The chords that were heard. Empty in piano recordings and in songs that an earlier version made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub harmony: crate::restyle::Harmony,
    /// Share of an eighth after which its second sixteenth is played.
    #[serde(default = "straight")]
    pub swing: f64,
}

fn straight() -> f64 {
    crate::swing::STRAIGHT
}

impl Song {
    pub fn hands(&self) -> crate::arrange::HandPair {
        let Some(places) = &self.left else {
            return crate::restyle::full_hands(&self.notes, self.tune.as_ref());
        };
        crate::note::parted(&self.notes, places)
    }

    /// The chord that was heard at a position, or the next one before the first.
    pub(crate) fn chord(&self, at: i32) -> Option<&crate::restyle::Change> {
        let change = self.harmony.iter().rfind(|c| c.start <= at);
        change.or(self.harmony.first())
    }

    /// Every tempo of the song, with the ending measured from the one before it.
    fn tempos(&self) -> Vec<(i32, f64)> {
        let closes = self.slowing.first().map_or(i32::MAX, |s| s.0);
        let mut tempos: Vec<_> = self.paces.iter().filter(|p| p.0 < closes).copied().collect();
        let last = tempos.last().map_or(1.0, |p| p.1);
        tempos.extend(self.slowing.iter().map(|(position, share)| (*position, last * share)));
        tempos
    }
}

/// The tempos between two positions, beginning with the one that `start` is played at.
pub(crate) fn tempos_within(tempos: &[(i32, f64)], start: i32, end: i32) -> Vec<(i32, f64)> {
    let begun = tempos.iter().rev().find(|t| t.0 <= start && t.1 != 1.0);
    let begun = begun.filter(|b| tempos.iter().all(|t| t.0 <= b.0 || t.0 > start));
    let later = tempos.iter().filter(|t| start < t.0 && t.0 < end).copied();
    begun.map(|b| (start, b.1)).into_iter().chain(later).collect()
}

/// What is written down between two visits. Levels other than those of the open arrangement are unsaved.
#[derive(Clone, Debug, Default, serde::Deserialize, serde::Serialize)]
pub struct Saved {
    levels: Vec<usize>,
    /// Proposals are numbered on from the stages, whose number may change.
    stages: usize,
    latest: Option<usize>,
    proposals: Vec<Vec<crate::propose::Spec>>,
    /// None in files from before there were arrangements.
    #[serde(default)]
    arrangements: Option<Vec<Arrangement>>,
    /// None for the original.
    #[serde(default)]
    open: Option<usize>,
}

/// Choices that the user can come back to. The proposals they refer to are the same for all arrangements of a song.
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
struct Arrangement {
    /// Counted through all versions of a song, and kept when another one is deleted.
    #[serde(default)]
    number: usize,
    /// None as long as the user has not given one.
    name: Option<String>,
    levels: Vec<usize>,
    latest: Option<usize>,
}

impl Saved {
    fn saved_levels(&self) -> Vec<usize> {
        let open = self.open.and_then(|i| self.arrangements.as_ref()?.get(i));
        open.map_or_else(|| vec![0; self.levels.len()], |a| a.levels.clone())
    }

    /// Whether there are choices that are in no arrangement.
    pub fn is_unsaved(&self) -> bool {
        // Before there were arrangements, choices were saved as they were made.
        self.arrangements.is_some() && self.levels != self.saved_levels()
    }

    /// Only the arrangements, with one of them open, if there are any.
    pub fn without_original(mut self) -> Option<Self> {
        let Some(arrangements) = &self.arrangements else {
            return self.levels.iter().any(|level| *level != 0).then_some(self);
        };
        if arrangements.is_empty() {
            return None;
        }
        self.open = self.open.filter(|i| *i < arrangements.len()).or(Some(0));
        self.levels = self.saved_levels();
        self.latest = None;
        Some(self)
    }

    /// The highest number that an arrangement has.
    pub fn highest_number(&self) -> usize {
        self.arrangements.iter().flatten().map(|a| a.number).max().unwrap_or(0)
    }
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct Arrangements {
    /// None for the original.
    pub open: Option<usize>,
    /// Whether there are choices that the open one does not have.
    pub unsaved: bool,
    /// The number of the next one.
    pub next: usize,
    #[serde(rename = "originalDifficulty")]
    pub original_difficulty: f64,
    /// Of the whole song in each stage.
    #[serde(rename = "stageDifficulties")]
    pub stage_difficulties: Vec<f64>,
    pub undoable: bool,
    pub redoable: bool,
    pub all: Vec<ArrangementState>,
}

#[derive(Debug, PartialEq, serde::Serialize)]
pub struct ArrangementState {
    pub number: usize,
    pub name: Option<String>,
    /// The stage of the whole song, if all of it has the same.
    pub stage: Option<usize>,
    pub difficulty: f64,
}

#[derive(Clone, Copy, Debug, serde::Deserialize)]
pub struct Preview {
    /// None for all of them.
    pub section: Option<usize>,
    pub stage: usize,
    /// Whether to show it wherever the phrase of the section comes back.
    #[serde(default)]
    pub everywhere: bool,
}

/// What a score can show besides the notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Extras {
    pub finger_numbers: bool,
    pub chord_names: bool,
    pub section_letters: bool,
}

/// Before somebody chooses.
impl Default for Extras {
    fn default() -> Self {
        Self {
            finger_numbers: false,
            chord_names: true,
            section_letters: true,
        }
    }
}

/// Notes to compare with: these stages of all sections, or the current ones, with the preview.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Against {
    pub levels: Option<Vec<usize>>,
    pub preview: Option<Preview>,
}

#[derive(Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct State {
    pub name: String,
    pub bars: usize,
    #[serde(rename = "firstNumber")]
    pub first_number: usize,
    #[serde(rename = "barBeats")]
    pub bar_beats: Vec<i32>,
    #[serde(rename = "beatSeconds")]
    pub beat_seconds: Vec<f64>,
    pub difficulty: f64,
    #[serde(rename = "originalDifficulty")]
    pub original_difficulty: f64,
    pub stages: Vec<String>,
    pub uneven: Vec<Uneven>,
    pub matched: bool,
    pub sections: Vec<SectionState>,
}

#[derive(Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct Uneven {
    pub bar: usize,
    pub was: f64,
    pub now: f64,
}

#[derive(Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct SectionState {
    /// The same for sections with the same phrase.
    pub letter: String,
    pub first: usize,
    pub end: usize,
    pub stage: usize,
    #[serde(rename = "stageDifficulties")]
    pub stage_difficulties: Vec<f64>,
    /// Other sections with the same phrase.
    pub same: Vec<usize>,
    pub proposals: Vec<ProposalState>,
    pub difficulty: f64,
}

#[derive(Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub struct ProposalState {
    /// The keys of the texts that describe it.
    pub name: Vec<String>,
    pub difficulty: f64,
}

/// A passage moved to start at zero.
pub struct Excerpt {
    pub right: Vec<crate::note::Note>,
    pub left: Vec<crate::note::Note>,
    pub bars: Vec<crate::note::Bar>,
    /// As in `Song::slowing`, for every change of tempo.
    pub tempos: Vec<(i32, f64)>,
    /// Where the pedal is renewed.
    pub pedal: Vec<i32>,
}

struct Proposal {
    spec: crate::propose::Spec,
    difficulty: f64,
    hands: crate::arrange::HandPair,
}

pub struct Session {
    size: crate::hand::Size,
    song: crate::session::Song,
    stages: Vec<crate::arrange::HandPair>,
    stage_difficulties: Vec<Vec<f64>>,
    signatures: Vec<i32>,
    /// Those that the song has no chords for are guessed from the notes, which is not good enough to print them or to
    /// spell notes by them.
    heard_chords: crate::restyle::Harmony,
    /// Otherwise they are eight bars each, wherever the music begins anew.
    knows_sections: bool,
    /// For each section, all that have its phrase, itself included.
    phrases: Vec<Vec<usize>>,
    parts: Vec<(usize, usize)>,
    pools: Vec<crate::propose::Pool>,
    passages: Vec<crate::propose::Passage>,
    /// For each section, oldest first. They are numbered on from the stages.
    proposals: Vec<Vec<Proposal>>,
    levels: Vec<usize>,
    /// The section last changed, which the others are matched to.
    latest: Option<usize>,
    /// What matching replaced.
    unmatched: Option<Vec<usize>>,
    arrangements: Vec<Arrangement>,
    /// The arrangement that `levels` were made from, or None for the original.
    open: Option<usize>,
    /// The highest number used in other versions of the song.
    taken: usize,
    /// What there was before each change since an arrangement was opened, latest last.
    history: Vec<Before>,
    /// What there was before each change was taken back, latest last.
    undone: Vec<Before>,
}

struct Before {
    levels: Vec<usize>,
    latest: Option<usize>,
    unmatched: Option<Vec<usize>>,
}

fn rounded(value: f64) -> f64 {
    (format!("{value:.1}")).parse().unwrap_or(value)
}

impl Session {
    /// # Panics
    ///
    /// The song needs bars, and its sections have to cover them.
    pub fn new(song: crate::session::Song, saved: Option<crate::session::Saved>, size: crate::hand::Size) -> Self {
        let mut session = Self::with_stages(song, size);
        if let Some(saved) = saved {
            session.restore(saved);
        }
        session.offer_first();
        session
    }

    /// Without proposals, which take longer than all the rest.
    ///
    /// # Panics
    ///
    /// Like `new`.
    pub fn with_stages(mut song: crate::session::Song, size: crate::hand::Size) -> Self {
        assert!(!song.bars.is_empty(), "a song needs bars");
        let count = song.bars.len();
        let knows_sections = !song.sections.is_empty();
        if !knows_sections {
            let eight = |first| crate::phrases::Section {
                first,
                stop: (first + 8).min(count),
            };
            song.sections = (0..count).step_by(8).map(eight).collect();
        }
        let (right, left) = song.hands();
        let sung = song.tune.as_ref().map(|t| t.notes.clone()).unwrap_or_default();
        let melody = crate::arrange::melody_of(&right, song.tune.as_ref());
        let stages = crate::stages::stages(&song, &(right.clone(), left.clone()), &melody, size);
        let signatures = crate::key::key_signatures(&[right.clone(), left.clone()].concat(), &song.bars);
        let line = if song.tune.is_some() { &sung } else { &melody };
        let passages: Vec<_> = song
            .sections
            .iter()
            .map(|s| crate::propose::Passage {
                right: right.clone(),
                left: left.clone(),
                bars: song.bars[s.first..s.stop].to_vec(),
                signatures: signatures[s.first..s.stop].to_vec(),
                melody: melody.clone(),
                sung: sung.clone(),
            })
            .collect();
        let pools = crate::threads::at_once(passages.len(), |s| {
            crate::propose::Pool::new(&passages[s], song.seconds_per_beat)
        });
        let heard_chords = song.harmony.clone();
        if song.harmony.is_empty() {
            let guessed = song.bars.iter();
            song.harmony = guessed
                .flat_map(|bar| crate::restyle::harmony(&right, &left, *bar))
                .collect();
        }
        let sections = song.sections.len();
        let mut session = Self {
            phrases: crate::phrases::same_phrases(&song.sections, &song.bars, line),
            parts: crate::balance::phrases(&song.sections, &song.bars, line),
            stages,
            stage_difficulties: vec![],
            signatures,
            heard_chords,
            knows_sections,
            pools,
            passages,
            proposals: (0..sections).map(|_| vec![]).collect(),
            levels: vec![0; sections],
            latest: None,
            unmatched: None,
            arrangements: vec![],
            open: None,
            taken: 0,
            history: vec![],
            undone: vec![],
            size,
            song,
        };
        session.stage_difficulties = crate::threads::at_once(sections, |s| {
            session
                .stages
                .iter()
                .map(|stage| session.section_difficulty(stage, s))
                .collect()
        });
        session
    }

    fn restore(&mut self, saved: crate::session::Saved) {
        let sections = self.levels.len();
        if saved.proposals.len() == sections {
            for (section, specs) in saved.proposals.into_iter().enumerate() {
                self.add_proposals(section, specs);
            }
        }
        self.latest = saved.latest.filter(|s| *s < sections);
        let moved = |stage: usize| {
            if stage >= saved.stages {
                stage - saved.stages + STAGES
            } else if stage == crate::restyle::SPARSE || crate::restyle::FORMER.contains(&stage) {
                crate::restyle::EASY
            } else {
                stage
            }
        };
        let known = |(level, proposals): (&usize, &Vec<Proposal>)| *level < STAGES + proposals.len();
        let restored = |levels: Vec<usize>| {
            let levels: Vec<usize> = levels.into_iter().map(moved).collect();
            (levels.len() == sections && levels.iter().zip(&self.proposals).all(known)).then_some(levels)
        };
        let levels = restored(saved.levels);
        let had_arrangements = saved.arrangements.is_some();
        let mut arrangements = vec![];
        for (i, arrangement) in saved.arrangements.into_iter().flatten().enumerate() {
            if let Some(levels) = restored(arrangement.levels) {
                if saved.open == Some(i) {
                    self.open = Some(arrangements.len());
                }
                let number = if arrangement.number == 0 {
                    arrangements.len() + 1
                } else {
                    arrangement.number
                };
                arrangements.push(Arrangement {
                    number,
                    levels,
                    ..arrangement
                });
            }
        }
        self.arrangements = arrangements;
        self.levels = levels.unwrap_or_else(|| self.saved_levels());
        // At that time choices were saved as they were made.
        if !had_arrangements && self.is_unsaved() {
            self.save_as_new(None);
        }
    }

    /// Those of the open arrangement or of the original.
    fn saved_levels(&self) -> Vec<usize> {
        self.open.map_or_else(
            || vec![0; self.levels.len()],
            |open| self.arrangements[open].levels.clone(),
        )
    }

    fn is_unsaved(&self) -> bool {
        self.levels != self.saved_levels()
    }

    /// Write the choices down in the open arrangement. The original always stays as it is.
    pub fn save(&mut self) {
        if let Some(open) = self.open {
            let arrangement = &mut self.arrangements[open];
            arrangement.levels.clone_from(&self.levels);
            arrangement.latest = self.latest;
        }
    }

    fn as_it_is(&self) -> Before {
        Before {
            levels: self.levels.clone(),
            latest: self.latest,
            unmatched: self.unmatched.clone(),
        }
    }

    fn remember(&mut self) {
        self.history.push(self.as_it_is());
        self.undone.clear();
    }

    fn forget(&mut self) {
        self.history.clear();
        self.undone.clear();
    }

    fn go_to(&mut self, before: Before) {
        self.levels = before.levels;
        self.latest = before.latest;
        self.unmatched = before.unmatched;
    }

    /// Take back the last change of the notes. What was saved stays saved.
    pub fn undo(&mut self) {
        if let Some(before) = self.history.pop() {
            self.undone.push(self.as_it_is());
            self.go_to(before);
        }
    }

    /// Make the change again that was taken back last.
    pub fn redo(&mut self) {
        if let Some(after) = self.undone.pop() {
            self.history.push(self.as_it_is());
            self.go_to(after);
        }
    }

    /// Number new arrangements on from this one.
    pub fn number_after(&mut self, taken: usize) {
        self.taken = taken;
    }

    fn next_number(&self) -> usize {
        let highest = self.arrangements.iter().map(|a| a.number).max().unwrap_or(0);
        1 + highest.max(self.taken)
    }

    /// Write the choices down in a new arrangement and go on with that one.
    pub fn save_as_new(&mut self, name: Option<String>) {
        let number = self.next_number();
        self.open = Some(self.arrangements.len());
        self.arrangements.push(Arrangement {
            number,
            name,
            levels: self.levels.clone(),
            latest: self.latest,
        });
    }

    /// Open an arrangement, or the original, and drop what is unsaved. Unknown ones change nothing.
    pub fn open(&mut self, index: Option<usize>) {
        let (levels, latest) = match index.map(|i| self.arrangements.get(i)) {
            None => (vec![0; self.levels.len()], None),
            Some(Some(arrangement)) => (arrangement.levels.clone(), arrangement.latest),
            Some(None) => return,
        };
        self.forget();
        self.open = index;
        self.levels = levels;
        self.latest = latest;
        self.unmatched = None;
    }

    /// Name the open arrangement, or take its name away.
    pub fn rename(&mut self, name: Option<String>) {
        if let Some(open) = self.open {
            self.arrangements[open].name = name;
        }
    }

    /// Delete the open arrangement and go back to the original.
    pub fn delete(&mut self) {
        if let Some(open) = self.open {
            self.arrangements.remove(open);
            self.open(None);
        }
    }

    pub fn arrangements(&self) -> crate::session::Arrangements {
        let state = |arrangement: &Arrangement| {
            let levels = &arrangement.levels;
            crate::session::ArrangementState {
                number: arrangement.number,
                name: arrangement.name.clone(),
                stage: levels
                    .first()
                    .copied()
                    .filter(|first| *first < STAGES && levels.iter().all(|level| level == first)),
                difficulty: crate::session::rounded(self.difficulty(&self.hands_at(levels, None))),
            }
        };
        crate::session::Arrangements {
            open: self.open,
            unsaved: self.is_unsaved(),
            next: self.next_number(),
            original_difficulty: crate::session::rounded(self.difficulty(&self.stages[0])),
            stage_difficulties: crate::threads::at_once(STAGES, |stage| {
                crate::session::rounded(self.difficulty(&self.stages[stage]))
            }),
            undoable: !self.history.is_empty(),
            redoable: !self.undone.is_empty(),
            all: self.arrangements.iter().map(state).collect(),
        }
    }

    pub fn saved(&self) -> crate::session::Saved {
        crate::session::Saved {
            levels: self.levels.clone(),
            stages: STAGES,
            latest: self.latest,
            proposals: self
                .proposals
                .iter()
                .map(|all| all.iter().map(|p| p.spec.clone()).collect())
                .collect(),
            arrangements: Some(self.arrangements.clone()),
            open: self.open,
        }
    }

    fn offer_first(&mut self) {
        let empty = |session: &Self, s: usize| session.proposals[s].is_empty();
        // Ranking is the slow part and does not depend on what other sections are offered.
        let waiting: Vec<usize> = (0..self.levels.len()).filter(|s| empty(self, *s)).collect();
        crate::threads::at_once(waiting.len(), |i| self.pools[waiting[i]].candidates().len());
        for section in waiting {
            if empty(self, section) {
                // A section with nothing to offer still has its stages.
                let _ = self.propose(section, None);
            }
        }
    }

    /// Add three more to the section and to the others with its phrase, of every level or only of the `wanted` one: 0 for
    /// easy, 1 for middling, 2 for full.
    pub fn propose(&mut self, section: usize, wanted: Option<usize>) -> Result<(), crate::propose::ProposalError> {
        let made = format!("{section}.{}", self.proposals[section].len());
        let mut specs = self.next_proposals(section, wanted)?;
        for (i, spec) in specs.iter_mut().enumerate() {
            spec.key = Some(format!("{made}.{i}"));
        }
        let group = self.phrases[section].clone();
        for &other in &group {
            let own = |spec: &crate::propose::Spec| {
                if other == section {
                    spec.clone()
                } else {
                    self.pools[other].adapted(spec)
                }
            };
            let adapted = specs.iter().map(own).collect();
            self.add_proposals(other, adapted);
        }
        let newest = |all: &[Proposal]| all.len() - specs.len();
        let own = &self.proposals[section];
        let order: Vec<_> = own[newest(own)..]
            .iter()
            .map(|p| (p.spec.key.clone(), p.difficulty))
            .collect();
        let place = |p: &Proposal| {
            order
                .iter()
                .find(|(key, _)| *key == p.spec.key)
                .map_or(0.0, |(_, d)| *d)
        };
        for other in group {
            let all = &mut self.proposals[other];
            let from = newest(all);
            all[from..].sort_by(|a, b| place(a).total_cmp(&place(b)));
        }
        Ok(())
    }

    fn next_proposals(
        &self,
        section: usize,
        wanted: Option<usize>,
    ) -> Result<Vec<crate::propose::Spec>, crate::propose::ProposalError> {
        let seen: Vec<_> = self.stages.iter().map(|stage| self.inside(&stage.1, section)).collect();
        let shown: Vec<_> = self.proposals[section].iter().map(|p| p.spec.clone()).collect();
        let others: Vec<_> = self.phrases[section]
            .iter()
            .filter(|o| **o != section)
            .map(|o| &self.pools[*o])
            .collect();
        self.pools[section].next(&seen, &shown, &others, wanted)
    }

    fn add_proposals(&mut self, section: usize, specs: Vec<crate::propose::Spec>) {
        let passage = &self.passages[section];
        let sung = passage.sung.iter().map(crate::note::place).collect();
        let written: crate::note::Places = passage.right.iter().map(crate::note::place).collect();
        let is_silent = |at: i32| self.song.stops.iter().any(|&(from, to)| (from..to).contains(&at));
        for spec in specs {
            let (mut right, left) = crate::propose::realize(&spec, passage);
            right.retain(|n| written.contains(&crate::note::place(n)) || !is_silent(n.start));
            let reached =
                |notes: &[crate::note::Note], hand| crate::stages::within_reach(notes, hand, self.size, &sung);
            let hands = (
                reached(&right, crate::note::Hand::Right),
                reached(&crate::stages::with_stops(&self.song, left), crate::note::Hand::Left),
            );
            let difficulty = self.section_difficulty(&hands, section);
            self.proposals[section].push(Proposal {
                spec,
                difficulty,
                hands,
            });
        }
    }

    /// Number that a stage of one section has in another section with the same phrase.
    fn same_proposal(&mut self, stage: usize, section: usize, other: usize) -> usize {
        if stage < STAGES || other == section {
            return stage;
        }
        let spec = self.proposals[section][stage - STAGES].spec.clone();
        // Proposals from before there were keys belong to one section only.
        let known = spec
            .key
            .as_ref()
            .and_then(|_| self.proposals[other].iter().position(|p| p.spec.key == spec.key));
        STAGES
            + known.unwrap_or_else(|| {
                let adapted = self.pools[other].adapted(&spec);
                self.add_proposals(other, vec![adapted]);
                self.proposals[other].len() - 1
            })
    }

    fn range(&self, section: usize) -> std::ops::Range<i32> {
        let crate::phrases::Section { first, stop, .. } = self.song.sections[section];
        self.song.bars[first].start..crate::restyle::bar_end(self.song.bars[stop - 1])
    }

    fn inside(&self, notes: &[crate::note::Note], section: usize) -> Vec<crate::note::Note> {
        let range = self.range(section);
        notes.iter().filter(|n| range.contains(&n.start)).copied().collect()
    }

    fn version(&self, section: usize, stage: usize) -> &crate::arrange::HandPair {
        self.stages
            .get(stage)
            .unwrap_or_else(|| &self.proposals[section][stage - STAGES].hands)
    }

    /// Current notes of both hands, or what they would be with the `preview`.
    pub fn hands(&self, preview: Option<crate::session::Preview>) -> crate::arrange::HandPair {
        self.hands_at(&self.levels, preview)
    }

    fn hands_at(&self, levels: &[usize], preview: Option<crate::session::Preview>) -> crate::arrange::HandPair {
        let (mut right, mut left) = (vec![], vec![]);
        for (section, level) in levels.iter().enumerate() {
            let stage = preview.and_then(|p| self.previewed(p, section)).unwrap_or(*level);
            let version = self.version(section, stage);
            right.extend(self.inside(&version.0, section));
            left.extend(self.inside(&version.1, section));
        }
        right.sort_by_key(|n| (n.start, n.pitch));
        left.sort_by_key(|n| (n.start, n.pitch));
        crate::arrange::separate_hands(right, left)
    }

    /// The stage that the preview gives to a section, if it is about it.
    fn previewed(&self, preview: crate::session::Preview, section: usize) -> Option<usize> {
        let Some(chosen) = preview.section.filter(|s| *s != section) else {
            return Some(preview.stage);
        };
        if !preview.everywhere || !self.phrases[chosen].contains(&section) {
            return None;
        }
        if preview.stage < STAGES {
            return Some(preview.stage);
        }
        let key = self.proposals[chosen][preview.stage - STAGES].spec.key.as_ref()?;
        let same = |p: &Proposal| p.spec.key.as_ref() == Some(key);
        Some(STAGES + self.proposals[section].iter().position(same)?)
    }

    /// Whether there is all that this refers to.
    pub fn has_all(&self, against: &crate::session::Against) -> bool {
        let known = |levels: &Vec<usize>| {
            levels.len() == self.levels.len() && levels.iter().enumerate().all(|(s, level)| self.has(Some(s), *level))
        };
        against.levels.as_ref().is_none_or(known) && against.preview.is_none_or(|p| self.has(p.section, p.stage))
    }

    /// Whether the section has this stage or proposal.
    pub fn has(&self, section: Option<usize>, stage: usize) -> bool {
        match section {
            None => stage < STAGES,
            Some(s) => self.proposals.get(s).is_some_and(|all| stage < STAGES + all.len()),
        }
    }

    /// Change a section, or `everywhere` that its phrase comes back, or without a section the whole song.
    pub fn set_stage(&mut self, stage: usize, section: Option<usize>, everywhere: bool) {
        self.remember();
        match section {
            None => self.levels.fill(stage),
            Some(section) => {
                let changed = if everywhere {
                    self.phrases[section].clone()
                } else {
                    vec![section]
                };
                for s in changed {
                    self.levels[s] = self.same_proposal(stage, section, s);
                }
            }
        }
        self.latest = section;
        self.unmatched = None;
    }

    /// Take as much out of the other sections as was taken out of the one changed last, so that the song keeps its shape.
    pub fn match_others(&mut self) {
        self.remember();
        let now = self.hands(None);
        let model = self.latest.unwrap_or_else(|| {
            let taken: Vec<f64> = (0..self.levels.len()).map(|s| self.thinned(&now, s).abs()).collect();
            (0..taken.len()).fold(0, |best, s| if taken[s] > taken[best] { s } else { best })
        });
        let taken = self.thinned(&now, model);
        let before = self.levels.clone();
        let groups: std::collections::BTreeSet<Vec<usize>> =
            self.phrases.iter().filter(|g| !g.contains(&model)).cloned().collect();
        // Sections with plain chords next to others would be as uneven in style.
        let level = self.levels[model];
        let chords = crate::restyle::CHORDS.contains(&level);
        let before_matching = self.uneven(&now).len();
        for s in self.phrases[model].clone() {
            self.levels[s] = self.same_proposal(level, model, s);
        }
        let apart = |session: &Self, group: &[usize], stage: usize| {
            (session.thinned(&session.stages[stage], group[0]) - taken).abs()
        };
        for group in &groups {
            let nearest = crate::restyle::PLAIN
                .into_iter()
                .min_by(|a, b| apart(self, group, *a).total_cmp(&apart(self, group, *b)));
            self.set_group(group, if chords { level } else { nearest.unwrap_or(0) });
        }
        // As much from every section on average may still be too much for one of its phrases.
        let rounds = if self.uneven(&self.hands(None)).is_empty() {
            0
        } else {
            2
        };
        for group in (0..rounds).flat_map(|_| &groups) {
            let options: Vec<usize> = chords
                .then_some(level)
                .into_iter()
                .chain(crate::restyle::PLAIN)
                .collect();
            let mut best: Option<((usize, bool, f64), usize)> = None;
            for stage in options {
                self.set_group(group, stage);
                let left_uneven = self.uneven(&self.hands(None)).len();
                let cost = (left_uneven, chords && stage != level, apart(self, group, stage));
                if best.is_none_or(|(least, _)| cost < least) {
                    best = Some((cost, stage));
                }
            }
            if let Some((_, stage)) = best {
                self.set_group(group, stage);
            }
        }
        if self.uneven(&self.hands(None)).len() > before_matching {
            self.levels = before;
        } else {
            self.unmatched = Some(before);
        }
    }

    fn set_group(&mut self, group: &[usize], stage: usize) {
        for s in group {
            self.levels[*s] = stage;
        }
    }

    fn uneven(&self, hands: &crate::arrange::HandPair) -> Vec<(usize, f64, f64)> {
        crate::balance::uneven(&self.stages[0], hands, &self.song.bars, &self.parts)
    }

    /// How many notes a section has compared with the original, in doublings.
    fn thinned(&self, hands: &crate::arrange::HandPair, section: usize) -> f64 {
        let count = |hands: &crate::arrange::HandPair| {
            1 + self.inside(&hands.0, section).len() + self.inside(&hands.1, section).len()
        };
        (count(hands) as f64 / count(&self.stages[0]) as f64).log2()
    }

    fn section_difficulty(&self, hands: &crate::arrange::HandPair, section: usize) -> f64 {
        let range = self.range(section);
        let cut = |notes: &[crate::note::Note]| -> Vec<_> {
            let moved = |n: crate::note::Note| crate::note::Note {
                start: n.start - range.start,
                ..n
            };
            self.inside(notes, section).into_iter().map(moved).collect()
        };
        let spb = self.song.seconds_per_beat;
        let duration = f64::from((range.end - range.start) / TICKS) * spb;
        let (right, left) = (cut(&hands.0), cut(&hands.1));
        crate::session::rounded(crate::hand::difficulty((&right, &left), spb, duration, self.size))
    }

    fn difficulty(&self, hands: &crate::arrange::HandPair) -> f64 {
        let song = &self.song;
        crate::hand::difficulty((&hands.0, &hands.1), song.seconds_per_beat, song.duration, self.size)
    }

    pub fn state(&self) -> crate::session::State {
        let clock = crate::sound::Clock::new(&self.song.tempos(), self.song.seconds_per_beat, self.song.swing);
        let end = self.song.bars.last().map_or(0, |b| crate::restyle::bar_end(*b));
        let hands = self.hands(None);
        let letters = crate::phrases::letters(&self.phrases);
        let section = |(s, section): (usize, &crate::phrases::Section)| crate::session::SectionState {
            letter: letters[s].clone(),
            first: section.first,
            end: section.stop,
            stage: self.levels[s],
            stage_difficulties: self.stage_difficulties[s].clone(),
            same: self.phrases[s].iter().copied().filter(|other| *other != s).collect(),
            proposals: self.proposals[s]
                .iter()
                .map(|p| crate::session::ProposalState {
                    name: p.spec.name.clone(),
                    difficulty: p.difficulty,
                })
                .collect(),
            difficulty: self.section_difficulty(&hands, s),
        };
        crate::session::State {
            name: self.song.name.clone(),
            bars: self.song.bars.len(),
            first_number: crate::note::first_number(&self.song.bars),
            bar_beats: self.song.bars.iter().map(|b| b.start / TICKS).collect(),
            beat_seconds: (0..=end / TICKS).map(|beat| clock.seconds_at(beat * TICKS)).collect(),
            difficulty: crate::session::rounded(self.difficulty(&hands)),
            original_difficulty: crate::session::rounded(self.difficulty(&self.stages[0])),
            stages: crate::restyle::STAGES.iter().map(ToString::to_string).collect(),
            uneven: self
                .uneven(&hands)
                .into_iter()
                .map(|(bar, was, now)| crate::session::Uneven { bar, was, now })
                .collect(),
            matched: self.unmatched.is_some(),
            sections: self.song.sections.iter().enumerate().map(section).collect(),
        }
    }

    /// Up to `count` bars, moved to start at zero.
    pub fn excerpt(
        &self,
        first: usize,
        count: usize,
        preview: Option<crate::session::Preview>,
    ) -> crate::session::Excerpt {
        let (right, left) = self.hands(preview);
        let first = first.min(self.song.bars.len() - 1);
        let bars = &self.song.bars[first..(first + count.max(1)).min(self.song.bars.len())];
        let (start, end) = (bars[0].start, bars.last().map_or(0, |b| crate::restyle::bar_end(*b)));
        let inside = |position: i32| (start..end).contains(&position);
        let cut = |notes: &[crate::note::Note]| {
            let moved = |n: &crate::note::Note| crate::note::Note {
                start: n.start - start,
                duration: n.duration.min(end - n.start),
                ..*n
            };
            notes.iter().filter(|n| inside(n.start)).map(moved).collect()
        };
        crate::session::Excerpt {
            right: cut(&right),
            left: cut(&left),
            bars: bars
                .iter()
                .map(|b| crate::note::Bar {
                    start: b.start - start,
                    ..*b
                })
                .collect(),
            tempos: crate::session::tempos_within(&self.song.tempos(), start, end)
                .into_iter()
                .map(|(p, share)| (p - start, share))
                .collect(),
            pedal: crate::pedal::pedal_changes(&right, &left, &self.song.bars, &self.song.harmony)
                .into_iter()
                .filter(|p| inside(*p))
                .map(|p| p - start)
                .collect(),
        }
    }

    /// Some bars of the score as they look in the whole of it, with the beats, counted from the first of these bars, that
    /// want white space in front of them.
    pub fn musicxml(
        &self,
        first: usize,
        count: usize,
        preview: Option<crate::session::Preview>,
        against: Option<&crate::session::Against>,
        extras: crate::session::Extras,
    ) -> (String, Vec<f64>) {
        let (right, left) = self.hands(preview);
        let against = against.map(|a| self.hands_at(a.levels.as_ref().unwrap_or(&self.levels), a.preview));
        let bars = &self.song.bars;
        let first = first.min(bars.len() - 1);
        let shown = first..(first + count.max(1)).min(bars.len());
        let (start, end) = (bars[first].start, crate::restyle::bar_end(bars[shown.end - 1]));
        let gaps = crate::layout::phrase_starts(&right)
            .into_iter()
            .filter(|p| start < *p && *p < end)
            .map(|p| f64::from(p - start) / f64::from(TICKS));
        let sections: Vec<_> = if extras.section_letters && self.knows_sections {
            let firsts = self.song.sections.iter().map(|s| s.first);
            firsts.zip(crate::phrases::letters(&self.phrases)).collect()
        } else {
            vec![]
        };
        let score = crate::score::Score {
            sections: &sections,
            title: &self.song.name,
            right: &right,
            left: &left,
            bars,
            signatures: &self.signatures,
            seconds_per_beat: self.song.seconds_per_beat,
            shown,
            slowing: &self.song.slowing,
            paces: &self.song.paces,
            pedal: &crate::pedal::pedal_changes(&right, &left, bars, &self.song.harmony),
            // Easier hands may have no sixteenths left to swing.
            against: against.as_ref(),
            harmony: &self.heard_chords,
            chords: if extras.chord_names { &self.heard_chords } else { &[] },
            fingers_for: extras.finger_numbers.then_some(self.size),
            swings: self.song.swing > crate::swing::STRAIGHT
                && right.iter().chain(&left).any(|n| n.start % (TICKS / 2) != 0),
        };
        (score.to_musicxml(), gaps.collect())
    }

    /// Whether there are chords to print.
    pub fn has_heard_chords(&self) -> bool {
        !self.heard_chords.is_empty()
    }

    /// Whether the sections are those of the music, which have letters in the score.
    pub fn has_heard_sections(&self) -> bool {
        self.knows_sections
    }

    pub fn sounding(&self, excerpt: &crate::session::Excerpt) -> Vec<crate::sound::Sounding> {
        let clock = crate::sound::Clock::new(&excerpt.tempos, self.song.seconds_per_beat, self.song.swing);
        let notes = [excerpt.right.as_slice(), &excerpt.left].concat();
        crate::sound::ringing(&notes, &excerpt.pedal, &clock)
    }

    pub fn song(&self) -> &crate::session::Song {
        &self.song
    }

    /// Give the song another name. The choices stay.
    pub fn rename_song(&mut self, name: String) {
        self.song.name = name;
    }

    /// A name that Windows allows, with what the `arrangement` is called.
    pub fn file_name(&self, arrangement: &str) -> String {
        let plain = |c: char| {
            if c.is_control() || r#"\/:*?"<>|"#.contains(c) {
                '_'
            } else {
                c
            }
        };
        let name = format!("{} - {arrangement}", self.song.name);
        let name: String = name.chars().map(plain).collect();
        name.trim_matches(|c| c == '.' || c == ' ').to_string()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_line_in_the_left_hand_is_kept_in_every_style() {
        let note = |start, duration, pitch, velocity| crate::note::Note {
            start,
            duration,
            pitch,
            velocity,
            onset: 0.0,
        };
        let bars: Vec<_> = (0..4)
            .map(|i| crate::note::Bar {
                start: i * 96,
                beats: 4,
            })
            .collect();
        // Beside the bass, above the chord and off the beat.
        let line = [(36, 12, 53), (48, 24, 60), (72, 24, 55)];
        let notes: Vec<_> = (0..4)
            .flat_map(|i| {
                let at = move |start: i32, duration, pitch, velocity| note(i * 96 + start, duration, pitch, velocity);
                let own = [
                    at(0, 96, 76, 96),
                    at(0, 24, 36, 60),
                    at(24, 12, 48, 60),
                    at(48, 24, 48, 60),
                ];
                own.into_iter()
                    .chain(line.map(move |(start, duration, pitch)| at(start, duration, pitch, 96)))
            })
            .collect();
        let sung: Vec<_> = notes.iter().filter(|n| n.pitch == 76).copied().collect();
        let song = super::Song {
            name: String::new(),
            notes: notes.clone(),
            easier: Some([notes.clone(), notes]),
            easy_left: None,
            heard: None,
            left: None,
            bars,
            seconds_per_beat: 0.5,
            duration: 8.0,
            tune: Some(crate::arrange::Tune {
                notes: sung,
                spans: vec![(0, 384)],
            }),
            sections: vec![crate::phrases::Section { first: 0, stop: 4 }],
            slowing: vec![],
            paces: vec![],
            stops: vec![],
            harmony: vec![],
            swing: super::straight(),
        };
        for span in [14.0, 20.0] {
            let session = super::Session::with_stages(song.clone(), crate::hand::Size { span });
            for stage in crate::restyle::CHORDS {
                let hands = &session.stages[stage];
                let is_played = |start, pitch| {
                    let mut both = hands.0.iter().chain(&hands.1);
                    both.any(|n| (n.start, n.pitch) == (start, pitch))
                };
                for bar in &session.song.bars {
                    for (start, _, pitch) in line {
                        assert!(
                            is_played(bar.start + start, pitch),
                            "style {stage}, {span} cm: {start} {pitch}"
                        );
                    }
                }
            }
        }
    }
}
