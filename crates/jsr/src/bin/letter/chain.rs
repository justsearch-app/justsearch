//! While the window is open, reading goes on: when a full run's slice ends and there is
//! still work a run can do now, the desk starts the next one after a quiet minute, on mains
//! power only. A run that ended without bringing the waiting work down stops the chain
//! until something it depends on changes (files, settings, a download, a language).
//!
//! A full run also finds work nobody has counted. Pages an earlier version of the cheap
//! reader read count as waiting (`recognition_again`) and keep their reading until read again;
//! other work an update leaves isn't counted. So one full run is due when none has
//! come to its end for a day or since these programs were put here, also for a person without
//! the background schedule. One that its time cut short goes on after the usual quiet minute, one that was
//! stopped or failed after ten minutes, and after four times as long with each further one in a
//! row, up to a day: on a full disk every run fails.
use crate::model_tools::{LISTEN, LOOK, MEANING, READER, usable};
use jsr_api::personal::FullLook;
use serde_json::{Value, json};
use std::time::{Duration, SystemTime};

/// How long the window waits after one full run that died or failed before it tries again.
const AFTER_A_BREAK: Duration = Duration::from_secs(10 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// The same after `breaks` of them in a row.
fn rest(breaks: u32) -> Duration {
    let further = if jsr_engine::plant("desktop-retries-failing-run-forever") {
        0
    } else {
        breaks.saturating_sub(1)
    };
    AFTER_A_BREAK
        .saturating_mul(4u32.saturating_pow(further))
        .min(DAY)
}

/// How long the desk leaves the computer alone between two runs.
pub const QUIET: Duration = Duration::from_secs(60);

/// What the window says about the chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chain {
    /// Nothing for the chain to do, or not its turn (paused, stuck, no index).
    Idle,
    /// Work is left, but the computer runs on battery.
    Mains,
    /// Work is left and reading goes on while the window is open; `ready` starts it now.
    Reading { ready: bool },
    /// No work is known, but no full run has looked for a day; `ready` starts one now. The
    /// window says nothing about it before it runs.
    Due { ready: bool },
}

/// When this program came to where it is: an update puts a new file here, whatever day the
/// file was built. Nothing for a time still to come, which a changed clock can leave.
pub fn placed(program: &std::path::Path, now: SystemTime) -> Option<SystemTime> {
    jsr_api::personal::placed(program)
        .filter(|put| *put <= now && !jsr_engine::plant("desktop-update-looks-old"))
}

/// No full run that came to its end started within a day and since the programs were
/// `placed`, and the last one, if it broke off, has rested long enough.
pub fn overdue(look: &FullLook, placed: Option<SystemTime>, now: SystemTime) -> bool {
    let since = |start: &Option<String>, from: SystemTime| {
        start
            .as_ref()
            .is_some_and(|start| *start >= jsr_settings::utc_time(from))
    };
    let day_ago = now - DAY;
    !jsr_engine::plant("desktop-never-looks-again")
        && !since(&look.finished, placed.map_or(day_ago, |at| at.max(day_ago)))
        && (!since(&look.broke, now - rest(look.breaks))
            || jsr_engine::plant("desktop-retries-at-once"))
}

impl Chain {
    pub fn label(self) -> Value {
        match self {
            Chain::Idle | Chain::Due { .. } => Value::Null,
            Chain::Mains => json!("mains"),
            Chain::Reading { .. } => json!("reading"),
        }
    }
}

pub struct Facts {
    pub work_on: bool,
    pub index_ok: bool,
    pub folders: bool,
    pub mains: bool,
    /// A run of this window or of the schedule is going, or a rebuild or saved change waits.
    pub working: bool,
    pub quiet_for: Duration,
    pub doable: u64,
    pub overdue: bool,
    pub signature: String,
}

/// Whether this computer can do a kind of work now: its reader, its languages or its model is
/// here. The chain counts by it, and by it the page says that a kind needs a download.
fn able(state: &Value, (language_wait, reader_wait): (bool, bool), kind: &str) -> bool {
    let (model, plant) = match kind {
        "recognition" => return !language_wait && !reader_wait,
        "listening" => (LISTEN, "desktop-chain-counts-sounds-without-model"),
        "photos" => (READER, "desktop-chain-counts-photos-without-reader"),
        "vectors" => (MEANING, "desktop-chain-counts-vectors-without-model"),
        "looks" | "scenes" => (LOOK, "desktop-chain-counts-looks-without-model"),
        _ => return true,
    };
    usable(state, model) || jsr_engine::plant(plant)
}

/// Waiting work a run can really do now, stage by stage in the order a file passes them: files
/// to read, pages to recognise together with recordings to hear and photos to read more
/// closely, meaning to prepare, pictures to look at, and long videos at more places.
pub fn stages(state: &Value, waits: (bool, bool)) -> [u64; 5] {
    let count = |kind: &str, name: &str| {
        let left = state["files"]["waiting"][name].as_u64().unwrap_or(0);
        if able(state, waits, kind) { left } else { 0 }
    };
    let later = count("listening", "sounds") + count("photos", "photos");
    [
        count("reading", "reading"),
        count("recognition", "recognition") + later,
        count("vectors", "vectors"),
        count("looks", "looks"),
        // A video that got its first looks may bring some of these.
        count("scenes", "scenes"),
    ]
}

/// What the last run noted about each kind, with what this computer can do by now: a model may
/// have come or gone since.
pub fn ahead(state: &Value, waits: (bool, bool)) -> Value {
    let mut ahead = state["ahead"].clone();
    // Nothing is made of a state without a note.
    let kinds = ahead.get_mut("kinds").and_then(Value::as_array_mut);
    for kind in kinds.into_iter().flatten() {
        if !jsr_engine::plant("desktop-ahead-of-the-last-run") {
            let name = kind["kind"].as_str().unwrap_or_default();
            kind["able"] = able(state, waits, name).into();
        }
    }
    ahead
}

pub fn doable(state: &Value, waits: (bool, bool)) -> u64 {
    stages(state, waits).iter().sum()
}

/// What a stuck chain waits to see change.
pub fn signature(state: &Value, settings_change: Option<u64>, waits: (bool, bool)) -> String {
    json!([
        settings_change,
        state["files"]["listed"],
        state["files"]["waiting"],
        state["models"],
        waits.0,
        waits.1
    ])
    .to_string()
}

/// Runs in a row whose waiting numbers changed without a drop before the chain rests.
const STALLS: u32 = 3;

#[derive(Default)]
pub struct Memory {
    /// The waiting stages when the current full run started; None before there was an index.
    before: Option<Option<[u64; 5]>>,
    stalls: u32,
    stuck: Option<String>,
}

impl Memory {
    /// A full run starts with these stages waiting, or without an index yet.
    pub fn started(&mut self, stages: Option<[u64; 5]>) {
        self.before = Some(stages);
    }

    /// A full run ended. For `asked`, a file somebody asked for, or for what else it gave way to
    /// (something to forget, changed settings), it may have ended before it got anywhere.
    pub fn learn(
        &mut self,
        asked: bool,
        look: &FullLook,
        after: [u64; 5],
        normal: bool,
        signature: String,
    ) {
        let forgets = look.gave_way && !jsr_engine::plant("desktop-chain-rests-after-forgetting");
        if asked || forgets {
            self.cut(after, normal, signature)
        } else {
            self.ended(after, normal, signature)
        }
    }

    /// The run ended early to make room for a file asked for: it says nothing about the work left.
    pub fn cut(&mut self, after: [u64; 5], normal: bool, signature: String) {
        self.before = None;
        if jsr_engine::plant("desktop-chain-rests-after-making-room") {
            self.ended(after, normal, signature);
        }
    }

    /// A full run ended. Work moves on from stage to stage, so a drop in an earlier stage is
    /// progress whatever later stages do; a first index is progress. Numbers that changed
    /// without such a drop (new files arrived) go on for at most three runs in a row; a run
    /// that changed nothing, or ended abnormally, stops the chain until something changes.
    pub fn ended(&mut self, after: [u64; 5], normal: bool, signature: String) {
        let before = self.before.take();
        let compared = match before {
            Some(None) if jsr_engine::plant("desktop-chain-first-index-from-zero") => {
                Some(std::cmp::Ordering::Equal)
            }
            Some(None) => Some(std::cmp::Ordering::Less),
            Some(Some(before)) if jsr_engine::plant("desktop-chain-sums-stages") => {
                Some(after.iter().sum::<u64>().cmp(&before.iter().sum()))
            }
            Some(Some(before)) => Some(after.cmp(&before)),
            None => None,
        };
        match compared {
            Some(std::cmp::Ordering::Less) if normal => {
                self.stalls = 0;
                self.stuck = None;
            }
            Some(std::cmp::Ordering::Greater) if normal && self.stalls + 1 < STALLS => {
                self.stalls += 1;
                self.stuck = None;
            }
            _ => {
                self.stalls = 0;
                self.stuck = Some(signature);
            }
        }
    }

    pub fn decide(&self, facts: &Facts) -> Chain {
        let stuck = self.stuck.as_deref() == Some(facts.signature.as_str())
            && !jsr_engine::plant("desktop-chain-ignores-no-progress");
        let work = facts.work_on || jsr_engine::plant("desktop-chain-ignores-pause");
        let quiet = facts.quiet_for >= QUIET || jsr_engine::plant("desktop-chain-without-rest");
        let ready = !facts.working && quiet;
        if !work || !facts.index_ok || !facts.folders {
            Chain::Idle
        } else if facts.doable == 0 || stuck {
            if facts.overdue && facts.mains {
                Chain::Due { ready }
            } else {
                Chain::Idle
            }
        } else if !facts.mains && !jsr_engine::plant("desktop-chain-on-battery") {
            Chain::Mains
        } else {
            Chain::Reading { ready }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Chain, Facts, FullLook, Memory, QUIET, ahead, doable, overdue, placed, signature};
    use serde_json::{Value, json};
    use std::time::{Duration, SystemTime};

    fn state(reading: u64, recognition: u64, vectors: u64, meaning: &str) -> Value {
        json!({"files":{"listed":15217,"waiting":{"reading":reading,"recognition":recognition,"vectors":vectors}},
               "models":[{"name":"eng","state":"not asked"},{"name":"bekko-a8m","state":meaning}]})
    }

    fn facts(state: &Value) -> Facts {
        Facts {
            work_on: true,
            index_ok: true,
            folders: true,
            mains: true,
            working: false,
            quiet_for: QUIET,
            doable: doable(state, (false, false)),
            overdue: false,
            signature: signature(state, Some(4), (false, false)),
        }
    }

    #[test]
    fn only_work_a_run_can_do_now_counts() {
        assert_eq!(
            doable(&state(0, 0, 13850, "not asked"), (false, false)),
            0,
            "no model, no vectors"
        );
        assert_eq!(doable(&state(0, 0, 13850, "usable"), (false, false)), 13850);
        assert_eq!(
            doable(&state(3, 4519, 0, "not asked"), (false, false)),
            4522
        );
        assert_eq!(
            doable(&state(3, 4519, 0, "not asked"), (true, false)),
            3,
            "pages waiting for a language"
        );
        assert_eq!(
            doable(&state(3, 4519, 0, "not asked"), (false, true)),
            3,
            "pages waiting for a reader"
        );
    }

    #[test]
    fn pictures_wait_only_for_a_model_that_is_there() {
        let waiting = |model: &str| {
            json!({"files":{"waiting":{"reading":0,"recognition":0,"vectors":0,"looks":7}},
                   "models":[{"name":"embeddinggemma-2","state":model}]})
        };
        assert_eq!(doable(&waiting("usable"), (false, false)), 7);
        assert_eq!(doable(&waiting("not checked"), (false, false)), 0);
    }

    #[test]
    fn a_video_that_brings_further_places_is_progress() {
        let waiting = |looks: u64, scenes: u64| {
            json!({"files":{"waiting":{"reading":0,"recognition":0,"vectors":0,"looks":looks,"scenes":scenes}},
                   "models":[{"name":"embeddinggemma-2","state":"usable"}]})
        };
        let [before, after] =
            [waiting(2, 0), waiting(1, 32)].map(|s| super::stages(&s, (false, false)));
        assert!(after < before, "{after:?}");
        assert_eq!(doable(&waiting(0, 32), (false, false)), 32);
    }

    #[test]
    fn recordings_wait_only_for_a_model_that_is_there() {
        let waiting = |model: &str| {
            json!({"files":{"waiting":{"reading":0,"recognition":2,"vectors":0,"sounds":3}},
                   "models":[{"name":"granite-speech-5","state":model}]})
        };
        assert_eq!(doable(&waiting("usable"), (false, false)), 5);
        assert_eq!(doable(&waiting("usable"), (true, false)), 3);
        assert_eq!(doable(&waiting("not checked"), (false, false)), 2);
    }

    /// The run that wrote the note had no speech model. It is here since.
    #[test]
    fn a_kind_can_be_done_as_soon_as_its_model_is_here() {
        let of = |model: &str| {
            let state = json!({"models":[{"name":"granite-speech-5","state":model}],
                "ahead":{"kinds":[{"kind":"reading","able":true},{"kind":"listening","able":false}]}});
            let ahead = ahead(&state, (false, false));
            [0, 1].map(|at: usize| ahead["kinds"][at]["able"] == true)
        };
        assert_eq!(of("usable"), [true, true]);
        assert_eq!(of("not asked"), [true, false]);
        assert_eq!(ahead(&json!({}), (false, false)), Value::Null);
    }

    #[test]
    fn a_run_that_made_room_for_a_file_asked_for_stops_no_chain() {
        let mut memory = Memory::default();
        let s = state(0, 4519, 0, "not asked");
        let ready = Chain::Reading { ready: true };
        let waiting = [0, 4519, 0, 0, 0];
        memory.started(Some(waiting));
        memory.cut(waiting, true, signature(&s, Some(4), (false, false)));
        assert_eq!(memory.decide(&facts(&s)), ready);
        // A run that nobody interrupted and that brought nothing down does.
        memory.started(Some(waiting));
        memory.ended(waiting, true, signature(&s, Some(4), (false, false)));
        assert_eq!(memory.decide(&facts(&s)), Chain::Idle);
    }

    #[test]
    fn a_run_that_gave_way_to_a_forgetting_stops_no_chain() {
        let s = state(0, 4519, 0, "not asked");
        let waiting = [0, 4519, 0, 0, 0];
        for gave_way in [true, false] {
            let mut memory = Memory::default();
            let look = FullLook {
                gave_way,
                ..FullLook::default()
            };
            memory.started(Some(waiting));
            let signature = signature(&s, Some(4), (false, false));
            memory.learn(false, &look, waiting, true, signature);
            let goes_on = memory.decide(&facts(&s)) == Chain::Reading { ready: true };
            assert_eq!(goes_on, gave_way);
        }
    }

    #[test]
    fn photos_wait_only_for_a_reader_that_is_there() {
        let waiting = |reader: &str| {
            json!({"files":{"waiting":{"reading":0,"recognition":0,"vectors":0,"photos":4}},
                   "models":[{"name":"ppocr6-small","state":reader}]})
        };
        assert_eq!(doable(&waiting("usable"), (false, false)), 4);
        assert_eq!(doable(&waiting("not checked"), (false, false)), 0);
    }

    #[test]
    fn the_chain_goes_on_after_a_quiet_minute_on_mains_while_work_is_on() {
        let memory = Memory::default();
        let s = state(0, 4519, 0, "not asked");
        assert_eq!(memory.decide(&facts(&s)), Chain::Reading { ready: true });
        let rest = Facts {
            quiet_for: QUIET - Duration::from_secs(1),
            ..facts(&s)
        };
        assert_eq!(
            memory.decide(&rest),
            Chain::Reading { ready: false },
            "a minute between runs"
        );
        let busy = Facts {
            working: true,
            ..facts(&s)
        };
        assert_eq!(
            memory.decide(&busy),
            Chain::Reading { ready: false },
            "never two runs"
        );
        let battery = Facts {
            mains: false,
            ..facts(&s)
        };
        assert_eq!(memory.decide(&battery), Chain::Mains);
        let paused = Facts {
            work_on: false,
            ..facts(&s)
        };
        assert_eq!(memory.decide(&paused), Chain::Idle, "pause stops the chain");
        assert_eq!(
            memory.decide(&facts(&state(0, 0, 0, "usable"))),
            Chain::Idle,
            "nothing left"
        );
    }

    #[test]
    fn a_program_put_here_today_is_new_whatever_day_it_was_built() {
        let folder = std::env::temp_dir().join(format!("jsr-placed-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("jsr");
        std::fs::write(&program, b"").unwrap();
        let built = SystemTime::now() - Duration::from_secs(40 * 24 * 3600);
        let file = std::fs::File::options().write(true).open(&program).unwrap();
        file.set_modified(built).unwrap();
        drop(file);
        let later = SystemTime::now() + Duration::from_secs(60);
        let put = placed(&program, later).unwrap();
        assert!(put > built + Duration::from_secs(39 * 24 * 3600), "{put:?}");
        assert_eq!(placed(&program, built), None, "a clock set back");
        assert_eq!(placed(&folder.join("none"), later), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_full_run_is_due_when_none_has_looked_for_a_day() {
        let now = std::time::UNIX_EPOCH + Duration::from_secs(1_798_000_000);
        let ago = |hours: u64| jsr_settings::utc_time(now - Duration::from_secs(hours * 3600));
        let minutes = |n: u64| jsr_settings::utc_time(now - Duration::from_secs(n * 60));
        let look = |finished: Option<String>, broke: Option<String>| FullLook {
            breaks: u32::from(broke.is_some()),
            finished,
            broke,
            ..FullLook::default()
        };
        assert!(overdue(&look(None, None), None, now));
        assert!(
            overdue(&look(Some(ago(25)), None), None, now),
            "an update may have come since"
        );
        assert!(!overdue(&look(Some(ago(23)), None), None, now));
        // Stopped with the window: not again at once, nor only tomorrow.
        assert!(!overdue(&look(None, Some(minutes(9))), None, now));
        assert!(overdue(&look(None, Some(minutes(11))), None, now));
        assert!(!overdue(&look(Some(ago(1)), Some(minutes(11))), None, now));
        // Updated two minutes ago: an earlier program's run three minutes ago is no look.
        let updated = Some(now - Duration::from_secs(120));
        assert!(overdue(&look(Some(minutes(3)), None), updated, now));
        assert!(!overdue(&look(Some(minutes(1)), None), updated, now));
        let memory = Memory::default();
        let due = || Facts {
            overdue: true,
            ..facts(&state(0, 0, 0, "not asked"))
        };
        assert_eq!(memory.decide(&due()), Chain::Due { ready: true });
        assert_eq!(memory.decide(&due()).label(), Value::Null);
        for (idle, why) in [
            (
                Facts {
                    mains: false,
                    ..due()
                },
                "battery",
            ),
            (
                Facts {
                    work_on: false,
                    ..due()
                },
                "paused",
            ),
            (
                Facts {
                    index_ok: false,
                    ..due()
                },
                "no index",
            ),
        ] {
            assert_eq!(memory.decide(&idle), Chain::Idle, "{why}");
        }
        let busy = Facts {
            working: true,
            ..due()
        };
        assert_eq!(memory.decide(&busy), Chain::Due { ready: false });
    }

    #[test]
    fn a_full_run_that_fails_every_time_is_tried_less_and_less_often() {
        let now = std::time::UNIX_EPOCH + Duration::from_secs(1_798_000_000);
        let due = |breaks: u32, minutes: u64| {
            let broke = Some(jsr_settings::utc_time(
                now - Duration::from_secs(minutes * 60),
            ));
            let look = FullLook {
                broke,
                breaks,
                ..FullLook::default()
            };
            overdue(&look, None, now)
        };
        for (breaks, rest) in [(1, 10), (2, 40), (3, 160), (4, 640), (5, 1440), (99, 1440)] {
            assert!(!due(breaks, rest - 1), "{breaks} failed, {rest} minutes");
            assert!(due(breaks, rest + 1), "{breaks} failed, {rest} minutes");
        }
    }

    /// After an update the pages an earlier reader version read count as waiting. Counted
    /// or not, the window starts a run at the same moments, none on battery, and stops once
    /// all are read again.
    #[test]
    fn pages_to_read_again_start_no_more_runs_than_the_update_did() {
        let starts = |chain: Chain| {
            matches!(
                chain,
                Chain::Reading { ready: true } | Chain::Due { ready: true }
            )
        };
        let uncounted = state(0, 0, 0, "not asked");
        let counted = state(0, 9010, 0, "not asked");
        let memory = Memory::default();
        for mains in [true, false] {
            for working in [true, false] {
                for quiet_for in [QUIET, QUIET - Duration::from_secs(1)] {
                    for work_on in [true, false] {
                        let at = |s: &Value| Facts {
                            mains,
                            working,
                            quiet_for,
                            work_on,
                            overdue: true,
                            ..facts(s)
                        };
                        let (before, now) =
                            (memory.decide(&at(&uncounted)), memory.decide(&at(&counted)));
                        let why = format!(
                            "mains {mains} working {working} quiet {quiet_for:?} work {work_on}"
                        );
                        assert_eq!(starts(now), starts(before), "{why}: {before:?} {now:?}");
                        if !mains {
                            assert!(!starts(now), "{why}: no run on battery");
                        }
                    }
                }
            }
        }
        // Run after run brings the count down; the run that reads the last pages has looked,
        // so nothing is due and the chain ends.
        let mut memory = Memory::default();
        let mut before = 9010;
        for after in [8466, 6173, 2966, 1680] {
            assert_eq!(
                run(&mut memory, Some([0, before, 0, 0, 0]), [0, after, 0, 0, 0]),
                Chain::Reading { ready: true },
                "{after} left"
            );
            before = after;
        }
        assert_eq!(
            run(&mut memory, Some([0, before, 0, 0, 0]), [0, 0, 0, 0, 0]),
            Chain::Idle
        );
        // A run that read none of them again rests as one that wasn't counted would.
        let mut stuck = Memory::default();
        run(&mut stuck, Some([0, 9010, 0, 0, 0]), [0, 9010, 0, 0, 0]);
        let same = json!({"files":{"listed":15217,"waiting":{"reading":0,"recognition":9010,"vectors":0,"looks":0}},
                          "models":[{"name":"bekko-a8m","state":"usable"}]});
        assert_eq!(stuck.decide(&facts(&same)), Chain::Idle);
        let due = Facts {
            overdue: true,
            ..facts(&same)
        };
        assert_eq!(stuck.decide(&due), Chain::Due { ready: true });
    }

    fn run(memory: &mut Memory, before: Option<[u64; 5]>, after: [u64; 5]) -> Chain {
        memory.started(before);
        let s = json!({"files":{"listed":15217,"waiting":{"reading":after[0],"recognition":after[1],"vectors":after[2],"looks":after[3]}},
                       "models":[{"name":"bekko-a8m","state":"usable"}]});
        let f = facts(&s);
        memory.ended(after, true, f.signature.clone());
        memory.decide(&f)
    }

    #[test]
    fn a_first_index_is_progress() {
        let mut memory = Memory::default();
        assert_eq!(
            run(&mut memory, None, [0, 4519, 0, 0, 0]),
            Chain::Reading { ready: true }
        );
    }

    #[test]
    fn work_moving_on_to_a_later_stage_is_progress() {
        let mut memory = Memory::default();
        assert_eq!(
            run(&mut memory, Some([10, 4519, 0, 0, 0]), [9, 4530, 0, 0, 0]),
            Chain::Reading { ready: true },
            "a PDF read, its pages wait"
        );
        assert_eq!(
            run(
                &mut memory,
                Some([0, 4519, 200, 0, 0]),
                [0, 4319, 400, 0, 0]
            ),
            Chain::Reading { ready: true },
            "pages recognised, their vectors wait"
        );
    }

    #[test]
    fn two_files_that_keep_failing_stop_the_chain_until_something_changes() {
        let mut memory = Memory::default();
        assert_eq!(
            run(&mut memory, Some([2, 0, 0, 0, 0]), [2, 0, 0, 0, 0]),
            Chain::Idle
        );
        let changed = state(3, 0, 0, "not asked");
        assert_eq!(
            memory.decide(&facts(&changed)),
            Chain::Reading { ready: true },
            "a new file"
        );
        let mut died = Memory::default();
        died.started(Some([0, 4519, 0, 0, 0]));
        let after = state(0, 3000, 0, "not asked");
        died.ended([0, 3000, 0, 0, 0], false, facts(&after).signature);
        assert_eq!(
            died.decide(&facts(&after)),
            Chain::Idle,
            "a run that died is not retried at once"
        );
        let download =
            json!({"files":after["files"],"models":[{"name":"bekko-a8m","state":"usable"}]});
        assert_eq!(
            died.decide(&facts(&download)),
            Chain::Reading { ready: true },
            "a download changes what a run can do"
        );
    }

    #[test]
    fn new_files_without_a_drop_go_on_for_three_runs_in_a_row() {
        let mut memory = Memory::default();
        assert_eq!(
            run(&mut memory, Some([5, 0, 0, 0, 0]), [7, 0, 0, 0, 0]),
            Chain::Reading { ready: true }
        );
        assert_eq!(
            run(&mut memory, Some([7, 0, 0, 0, 0]), [9, 0, 0, 0, 0]),
            Chain::Reading { ready: true }
        );
        assert_eq!(
            run(&mut memory, Some([9, 0, 0, 0, 0]), [11, 0, 0, 0, 0]),
            Chain::Idle,
            "the third run in a row"
        );
        let mut again = Memory::default();
        run(&mut again, Some([5, 0, 0, 0, 0]), [7, 0, 0, 0, 0]);
        run(&mut again, Some([7, 0, 0, 0, 0]), [6, 0, 0, 0, 0]);
        assert_eq!(
            run(&mut again, Some([6, 0, 0, 0, 0]), [8, 0, 0, 0, 0]),
            Chain::Reading { ready: true },
            "a drop starts the count again"
        );
    }
}
