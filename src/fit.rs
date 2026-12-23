//! Fits what the model wrote to this desktop and to the words of the request.
//!
//! The model knows one switch for the dock and one mute key each for the
//! speakers and the microphone. What the switch means has changed between
//! releases of Omarchy, and a mute key turns the sound on as often as off. So
//! the request's own words say which way it goes, and the desktop says how it
//! is now. The model's replies and the test files keep the plain commands.

use crate::action::Action;
use crate::catalog::Catalog;
use crate::request::parts;
use crate::system::{words, System};

/// One of the two things that can be muted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    Microphone,
    Speakers,
}

impl Sound {
    const BOTH: [Sound; 2] = [Sound::Microphone, Sound::Speakers];

    /// The Omarchy command, which only knows how to flip it.
    pub fn toggle(self) -> Vec<String> {
        match self {
            Sound::Microphone => words(&["audio", "input", "mute"]),
            Sound::Speakers => words(&["audio", "output", "volume", "mute-toggle"]),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Sound::Microphone => "microphone",
            Sound::Speakers => "sound",
        }
    }

    /// `audio input muted on` in a plan. These are Makase's own words, not a
    /// command of Omarchy, so that a plan holds what the user asked for and
    /// the state is read again when they press Enter.
    fn spelled(self, muted: bool) -> Vec<String> {
        let side = if self == Sound::Microphone { "input" } else { "output" };
        words(&["audio", side, "muted", if muted { "on" } else { "off" }])
    }

    /// Whether it is muted now. `None` when the desktop does not say.
    pub fn is_muted(self, sys: &dyn System) -> Option<bool> {
        let read = |program: &str, args: &[&str]| sys.run(program, &words(args)).ok().filter(|out| out.ok).map(|out| out.stdout);
        match self {
            // With no microphone wpctl prints an error and still ends well.
            Sound::Microphone => read("wpctl", &["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
                .filter(|text| text.starts_with("Volume:"))
                .map(|text| text.contains("MUTED")),
            // The output Omarchy's own mute key acts on.
            Sound::Speakers => {
                let sink = read("omarchy", &["audio", "output", "sink"])?;
                let sink = sink.trim();
                if sink.is_empty() || sink.starts_with('-') || sink.contains(char::is_whitespace) {
                    return None;
                }
                match read("env", &["LC_ALL=C", "pactl", "get-sink-mute", sink])?.trim() {
                    "Mute: yes" => Some(true),
                    "Mute: no" => Some(false),
                    _ => None,
                }
            }
        }
    }
}

/// What `argv` mutes or unmutes, if it is one of Makase's own words for that.
pub fn mute(argv: &[String]) -> Option<(Sound, bool)> {
    Sound::BOTH
        .iter()
        .flat_map(|sound| [(*sound, true), (*sound, false)])
        .find(|(sound, muted)| sound.spelled(*muted) == argv)
}

/// The words of one part of a request, in lower case and without their marks.
fn plain(part: &str) -> Vec<String> {
    let edge = |c: char| !c.is_alphanumeric();
    part.to_lowercase()
        .replace('\u{2019}', "'")
        .split(' ')
        .map(|word| word.trim_matches(edge).to_string())
        .collect()
}

fn has(part: &[String], list: &[&str]) -> bool {
    part.iter().any(|word| list.contains(&word.as_str()))
}

fn turned(part: &[String], way: &str) -> bool {
    let verb = |word: &String| ["turn", "switch", "turning", "switching", "shut"].contains(&word.as_str());
    part.iter().position(verb).is_some_and(|at| part[at + 1..].iter().any(|word| word == way))
}

const NOT: &[&str] = &["stop", "never", "don't", "dont", "not", "no", "without", "disable"];

/// Which way the request wants it: `true` for muted. `None` when it asks for
/// the other way than it is now, or does not say.
fn wants_muted(sound: Sound, text: &str) -> Option<bool> {
    const MIC: &[&str] = &["mic", "microphone", "mics", "microphones", "input"];
    let said = parts(text);
    let mut ways = said
        .iter()
        .map(|part| plain(part))
        .filter(|part| has(part, MIC) == (sound == Sound::Microphone))
        .filter_map(|part| {
            // "stop muting my mic" and "my mic is muted" are said when it is
            // muted. The plain key does the right thing there.
            if has(&part, &["toggle", "is", "why", "keeps"]) || has(&part, NOT) && !has(&part, &["disable"]) {
                return None;
            }
            let starts = |start: &str| part.iter().any(|word| word.starts_with(start));
            // "mute and turn on the night light" turns something else on.
            let about = sound == Sound::Microphone || has(&part, &["sound", "sounds", "audio", "speaker", "speakers", "volume", "headphones"]);
            if starts("unmut") || starts("unmmut") || starts("un-mut") || starts("unsilenc") || about && (has(&part, &["enable"]) || turned(&part, "on")) {
                Some(false)
            } else if starts("mut") || starts("silenc") || about && has(&part, &["disable", "quiet", "off"]) {
                Some(true)
            } else {
                None
            }
        });
    let first = ways.next()?;
    // "mute, then unmute" says both.
    ways.all(|way| way == first).then_some(first)
}

/// How the request wants the dock, in the words of Omarchy 4.6. `hides` is
/// what the model made of it.
fn dock(text: &str, hides: bool) -> &'static str {
    let said = parts(text);
    let part = said.iter().map(|part| plain(part)).find(|part| has(part, &["dock"])).unwrap_or_else(|| plain(text));
    let hiding = part
        .iter()
        .any(|word| word.starts_with("hid") || word.starts_with("autohid") || word.starts_with("auto-hid"));
    if hiding {
        return if has(&part, NOT) || turned(&part, "off") || has(&part, &["off"]) {
            "always"
        } else {
            "hidden"
        };
    }
    if has(&part, NOT) || turned(&part, "off") || has(&part, &["off", "remove", "kill", "close", "rid"]) {
        "off"
    } else if turned(&part, "on") || has(&part, &["enable", "on"]) {
        // How Omarchy ships it.
        "first-app"
    } else if hides {
        "hidden"
    } else {
        "always"
    }
}

/// `actions` for this desktop. An error is a sentence for the user.
pub fn fit(text: &str, actions: Vec<Action>, catalog: &Catalog) -> Result<Vec<Action>, String> {
    let fitted = |action: Action| -> Result<Action, String> {
        let Action::Cmd { argv } = &action else { return Ok(action) };
        if let Some(muted) = Sound::BOTH
            .iter()
            .find(|sound| sound.toggle() == *argv)
            .and_then(|sound| wants_muted(*sound, text).map(|muted| sound.spelled(muted)))
        {
            return Ok(Action::Cmd { argv: muted });
        }
        let [first, second, value] = argv.as_slice() else { return Ok(action) };
        if first != "dock" || second != "autohide" {
            return Ok(action);
        }
        let way = dock(text, value == "on");
        // The newer Omarchy has all four. The one before it hides or shows.
        if catalog.renamed(argv).is_some() {
            return Ok(Action::Cmd {
                argv: words(&["dock", "visibility", way]),
            });
        }
        match way {
            "off" => Err("This Omarchy cannot turn the dock off. It can keep it out of sight until you point at the edge. For that, type: hide the dock".into()),
            "hidden" => Ok(Action::Cmd {
                argv: words(&["dock", "autohide", "on"]),
            }),
            _ => Ok(Action::Cmd {
                argv: words(&["dock", "autohide", "off"]),
            }),
        }
    };
    actions.into_iter().map(fitted).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::fake::FakeSystem;

    fn cmd(line: &str) -> Action {
        Action::Cmd {
            argv: line.split(' ').map(String::from).collect(),
        }
    }

    fn omarchy(version: &str) -> Catalog {
        Catalog::from_json(match version {
            "4.5" => include_str!("../tests/fixtures/commands-4.5.0.json"),
            _ => include_str!("../tests/fixtures/commands-4.6.0.json"),
        })
        .unwrap()
    }

    #[test]
    fn the_dock_does_what_the_request_says_on_both_releases() {
        for (typed, model, new, old) in [
            ("always show the dock", "off", "always", "off"),
            ("keep the dock visible all the time", "off", "always", "off"),
            ("stop hiding the dock", "off", "always", "off"),
            ("never hide the dock", "off", "always", "off"),
            ("turn off dock autohide", "off", "always", "off"),
            ("show the dock", "off", "always", "off"),
            ("hide the dock", "on", "hidden", "on"),
            ("auto hide the dock", "on", "hidden", "on"),
            ("the dock should hide itself", "on", "hidden", "on"),
            ("turn on dock autohide", "on", "hidden", "on"),
            ("turn on the dock", "off", "first-app", "off"),
            ("turn off the dock", "off", "off", ""),
            ("disable the dock", "off", "off", ""),
            ("get rid of the dock", "on", "off", ""),
            // The other part is about something else.
            ("turn off bluetooth and show the dock", "off", "always", "off"),
        ] {
            let action = cmd(&format!("dock autohide {model}"));
            assert_eq!(
                fit(typed, vec![action.clone()], &omarchy("4.6")).unwrap(),
                [cmd(&format!("dock visibility {new}"))],
                "{typed}"
            );
            match fit(typed, vec![action], &omarchy("4.5")) {
                Ok(got) => assert_eq!(got, [cmd(&format!("dock autohide {old}"))], "{typed}"),
                Err(why) => assert!(old.is_empty() && why.contains("hide the dock"), "{typed}: {why}"),
            }
        }
    }

    #[test]
    fn mute_means_mute_and_unmute_means_unmute() {
        let (mic, speakers) = (cmd("audio input mute"), cmd("audio output volume mute-toggle"));
        for (typed, action, wanted) in [
            ("mute the microphone", &mic, "audio input muted on"),
            ("mute my mic", &mic, "audio input muted on"),
            ("my mic should be muted", &mic, "audio input muted on"),
            ("silence my microphone", &mic, "audio input muted on"),
            ("turn off the mic", &mic, "audio input muted on"),
            ("unmute my mic", &mic, "audio input muted off"),
            ("turn my mic on", &mic, "audio input muted off"),
            ("toggle my mic", &mic, "audio input mute"),
            ("my mic is muted", &mic, "audio input mute"),
            ("stop muting my mic", &mic, "audio input mute"),
            ("mute", &speakers, "audio output muted on"),
            ("Unmute!", &speakers, "audio output muted off"),
            ("silence the speakers", &speakers, "audio output muted on"),
            ("turn the sound off", &speakers, "audio output muted on"),
            ("turn the sound back on", &speakers, "audio output muted off"),
            ("toggle mute", &speakers, "audio output volume mute-toggle"),
            ("mute and turn on the night light", &speakers, "audio output muted on"),
            ("mute the mic and unmute the speakers", &mic, "audio input muted on"),
            ("mute the mic and unmute the speakers", &speakers, "audio output muted off"),
            ("mute and then unmute", &speakers, "audio output volume mute-toggle"),
        ] {
            assert_eq!(fit(typed, vec![action.clone()], &omarchy("4.6")).unwrap(), [cmd(wanted)], "{typed}");
        }
        // A key keeps the plain command, which works both ways.
        let key = Action::Bind {
            keys: "SUPER + M".into(),
            label: "Mute".into(),
            target: crate::action::BindTarget::Run(words(&["audio", "input", "mute"])),
        };
        assert_eq!(fit("bind super+m to mute the mic", vec![key.clone()], &omarchy("4.6")).unwrap(), [key]);
    }

    #[test]
    fn the_desktop_says_what_is_muted() {
        let sys = FakeSystem::default();
        assert_eq!((Sound::Microphone.is_muted(&sys), Sound::Speakers.is_muted(&sys)), (None, None));
        sys.reply("wpctl get-volume @DEFAULT_AUDIO_SOURCE@", "Volume: 0.40 [MUTED]\n");
        assert_eq!(Sound::Microphone.is_muted(&sys), Some(true));
        sys.reply("wpctl get-volume @DEFAULT_AUDIO_SOURCE@", "Volume: 0.40\n");
        assert_eq!(Sound::Microphone.is_muted(&sys), Some(false));
        sys.reply("omarchy audio output sink", "alsa_output.pci\n")
            .reply("env LC_ALL=C pactl get-sink-mute alsa_output.pci", "Mute: yes\n");
        assert_eq!(Sound::Speakers.is_muted(&sys), Some(true));
        sys.reply("env LC_ALL=C pactl get-sink-mute alsa_output.pci", "Mute: no\n");
        assert_eq!(Sound::Speakers.is_muted(&sys), Some(false));
        sys.fail("omarchy audio output sink", "no such command");
        assert_eq!(Sound::Speakers.is_muted(&sys), None);
    }
}
